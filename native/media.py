from pathlib import Path
import time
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
        self.reset()
        self.segmentation_count=0

    def segment(self,rgb,mode,bgr=False):
        import mediapipe as mp
        if self.model is None:
            vision=mp.tasks.vision
            self.model=vision.ImageSegmenter.create_from_options(vision.ImageSegmenterOptions(
                base_options=mp.tasks.BaseOptions(model_asset_buffer=(ASSETS/'selfie.tflite').read_bytes()),
                output_confidence_masks=True,output_category_mask=False))
        small=cv2.resize(rgb,(256,256),dst=self.small)
        if bgr:small=cv2.cvtColor(small,cv2.COLOR_BGR2RGB)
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

    def cutout(self,bgr,now):
        # Compare against the last inference, not the immediately preceding frame.
        # Reuse at most one mask at 30 fps, and refresh on local movement.
        probe=cv2.resize(bgr,(128,128))
        refresh=self.mask is None or now-self.last_mask>=.055 or now<self.last_mask
        if not refresh:
            diff=cv2.absdiff(probe,self.probe)
            changed=cv2.inRange(diff,(0,0,0),(15,15,15))
            refresh=changed.size-cv2.countNonZero(changed)>=32
        if refresh:
            self.mask=self.segment(bgr,2,bgr=True)
            self.segmentation_count+=1
            self.last_mask=now
            self.probe=probe
            self.png=None
        return self.mask

    def render(self,bgr,mode,send,generation,preview=True,now=None):
        # PyAV provides BGR directly for JPEG. Only convert the small model
        # input and the separate Qt preview to RGB.
        key=(generation,mode,bgr.shape)
        if self.key!=key:
            self.reset()
            self.key=key
        mask=None
        if mode==2:
            mask=self.cutout(bgr,time.monotonic() if now is None else now)
        elif mode:
            alpha=self.segment(bgr,mode,bgr=True)
            size=bgr.shape[1],bgr.shape[0]
            bg=cv2.resize(cv2.GaussianBlur(self.small,(25,25),7),size)
            alpha=cv2.resize(alpha,size)
            # Blend strips into the private background buffer. Only the strip
            # needs float weights. Never mutate an array owned by PyAV.
            for start in range(0,size[1],96):
                rows=slice(start,start+96)
                a=alpha[rows].astype('float32')
                a*=1/255
                cv2.blendLinear(bgr[rows],bg[rows],a,1-a,dst=bg[rows])
            bgr=bg
            del bg,a,alpha
        if send and mask is not None and self.png is None:
            self.png=cv2.imencode('.png',mask)[1]
        packet=pack(bgr,mask,self.png) if send else None
        if not preview:return None,packet
        h,w=bgr.shape[:2]
        scale=min(1,960/max(h,w))
        if scale<1:
            bgr=cv2.resize(bgr,(max(1,round(w*scale)),max(1,round(h*scale))))
        if mask is None:
            preview=cv2.cvtColor(bgr,cv2.COLOR_BGR2RGB)
        else:
            preview=cv2.cvtColor(bgr,cv2.COLOR_BGR2RGBA)
            preview[:,:,3]=cv2.resize(mask,(preview.shape[1],preview.shape[0]))
        return preview,packet

    def reset(self):
        self.key=self.matte.previous=None
        self.probe=self.mask=self.png=None
        self.last_mask=0

    def close(self):
        self.reset()
        if self.model:self.model.close()
        self.model=None


def overlay(rgb,mask):
    h,w=rgb.shape[:2]
    rgba=cv2.cvtColor(rgb,cv2.COLOR_RGB2RGBA)
    rgba[:,:,3]=cv2.resize(mask,(w,h))
    return rgba


def pack(bgr,mask,png=None):
    jpg=cv2.imencode('.jpg',bgr,[cv2.IMWRITE_JPEG_QUALITY,94])[1]
    if mask is None:return b''.join((bytes(4),jpg))
    alpha=png if png is not None else cv2.imencode('.png',mask)[1]
    return b''.join((jpg.nbytes.to_bytes(4,'little'),jpg,alpha))


def encode(rgb):
    if rgb.shape[2]==4:
        return pack(cv2.cvtColor(rgb,cv2.COLOR_RGBA2BGR),cv2.resize(rgb[:,:,3],(256,256)))
    return pack(cv2.cvtColor(rgb,cv2.COLOR_RGB2BGR),None)
