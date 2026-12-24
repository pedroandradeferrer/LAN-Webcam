from pathlib import Path
import cv2, numpy as np

ASSETS=Path(__file__).resolve().parent/'assets'
cv2.setNumThreads(2)

class Matte:
    """Edge-aware refinement and temporal stabilization at model resolution."""
    previous=None

    def refine(self,confidence,small):
        guide=cv2.cvtColor(small,cv2.COLOR_RGB2GRAY).astype(np.float32)/255
        def mean(x):
            return cv2.blur(x,(5,5))
        # Local linear model. Stabilize nearly flat regions with a noise floor.
        g=mean(guide)
        p=mean(confidence)
        slope=(mean(guide*confidence)-g*p)/(mean(guide*guide)-g*g+.0025)
        alpha=mean(slope)*guide+mean(p-slope*g)
        alpha=np.clip((alpha-.23)*440,0,255)
        if self.previous is not None:
            # Preserve motion and hard cuts. Smooth only small changes.
            weight=np.maximum(0,1-np.abs(alpha-self.previous)/48)*.60
            alpha+=(self.previous-alpha)*weight
        self.previous=alpha
        return alpha.astype(np.uint8)


class Effects:
    def __init__(self):
        self.model=None
        self.matte=Matte()
        self.small=np.empty((256,256,3),np.uint8)
        self.bgr=None
        self.key=None

    def segment(self,rgb,mode):
        import mediapipe as mp
        if self.model is None:
            vision=mp.tasks.vision
            self.model=vision.ImageSegmenter.create_from_options(vision.ImageSegmenterOptions(
                base_options=mp.tasks.BaseOptions(model_asset_buffer=(ASSETS/'selfie.tflite').read_bytes()),
                output_confidence_masks=True,output_category_mask=False))
        small=cv2.resize(rgb,(256,256),dst=self.small)
        result=self.model.segment(mp.Image(image_format=mp.ImageFormat.SRGB,data=small))
        # MediaPipe may expose H x W x 1. Normalize before arithmetic to
        # prevent NumPy broadcasting a two-dimensional guide to H x W x W.
        confidence=result.confidence_masks[0].numpy_view().reshape(256,256)
        if mode==2:
            return self.matte.refine(confidence,small)
        mask=np.clip((confidence-.23)*440,0,255).astype('uint8')
        return cv2.GaussianBlur(mask,(5,5),1)

    def process(self,rgb,mode):
        if mode!=2:self.matte.previous=None
        if not mode:return rgb
        mask=self.segment(rgb,mode)
        if mode==2:return overlay(rgb,mask)
        size=rgb.shape[1],rgb.shape[0]
        bg=cv2.resize(cv2.GaussianBlur(self.small,(25,25),7),size)
        a=cv2.resize(mask,size).astype('float32')/255
        return cv2.blendLinear(rgb,bg,a,1-a)

    def render(self,rgb,mode,send,generation):
        # Only the single media worker owns scratch buffers. Never return them.
        key=(generation,mode,rgb.shape)
        if self.key!=key:
            self.key=key
            self.matte.previous=None
        mask=None
        if mode==2:
            mask=self.segment(rgb,mode)
        elif mode:
            rgb=self.process(rgb,mode)
        packet=None
        if send:
            if self.bgr is None or self.bgr.shape!=rgb.shape:
                self.bgr=np.empty(rgb.shape,np.uint8)
            cv2.cvtColor(rgb,cv2.COLOR_RGB2BGR,dst=self.bgr)
            packet=pack(self.bgr,mask)
        else:self.bgr=None
        h,w=rgb.shape[:2]
        scale=min(1,960/max(h,w))
        if scale<1:
            rgb=cv2.resize(rgb,(max(1,round(w*scale)),max(1,round(h*scale))))
        return (overlay(rgb,mask) if mask is not None else rgb),packet

    def reset(self):
        self.bgr=self.key=self.matte.previous=None

    def close(self):
        self.reset()
        if self.model:self.model.close()
        self.model=None


def overlay(rgb,mask):
    h,w=rgb.shape[:2]
    rgba=cv2.cvtColor(rgb,cv2.COLOR_RGB2RGBA)
    rgba[:,:,3]=cv2.resize(mask,(w,h))
    return rgba


def pack(bgr,mask):
    jpg=cv2.imencode('.jpg',bgr,[cv2.IMWRITE_JPEG_QUALITY,94])[1]
    if mask is None:return b''.join((bytes(4),jpg))
    alpha=cv2.imencode('.png',mask)[1]
    return b''.join((jpg.nbytes.to_bytes(4,'little'),jpg,alpha))


def encode(rgb):
    if rgb.shape[2]==4:
        return pack(cv2.cvtColor(rgb,cv2.COLOR_RGBA2BGR),cv2.resize(rgb[:,:,3],(256,256)))
    return pack(cv2.cvtColor(rgb,cv2.COLOR_RGB2BGR),None)
