from pathlib import Path
import cv2, numpy as np

ASSETS=Path(__file__).resolve().parent/'assets'
cv2.setNumThreads(2)

class Effects:
    model=None
    def process(self,rgb,mode):
        if not mode:return rgb
        import mediapipe as mp
        if self.model is None:
            vision=mp.tasks.vision
            self.model=vision.ImageSegmenter.create_from_options(vision.ImageSegmenterOptions(
                base_options=mp.tasks.BaseOptions(model_asset_buffer=(ASSETS/'selfie.tflite').read_bytes()),
                output_confidence_masks=True,output_category_mask=False))
        small=cv2.resize(rgb,(256,256))
        result=self.model.segment(mp.Image(image_format=mp.ImageFormat.SRGB,data=small))
        mask=np.clip((result.confidence_masks[0].numpy_view()-.23)*440,0,255).astype('uint8')
        mask=cv2.GaussianBlur(mask,(5,5),1)
        size=rgb.shape[1],rgb.shape[0]
        alpha=cv2.resize(mask,size)
        if mode==2:
            return cv2.merge((*cv2.split(rgb),alpha))
        bg=cv2.resize(cv2.GaussianBlur(small,(25,25),7),size)
        a=alpha.astype('float32')/255
        return cv2.blendLinear(rgb,bg,a,1-a)

    def close(self):
        if self.model:self.model.close()

def encode(rgb):
    if rgb.shape[2]==4:
        # Retain transparency while keeping JPEG detail in the foreground.
        jpg=cv2.imencode('.jpg',cv2.cvtColor(rgb,cv2.COLOR_RGBA2BGR),[cv2.IMWRITE_JPEG_QUALITY,94])[1].tobytes()
        alpha=cv2.imencode('.png',cv2.resize(rgb[:,:,3],(256,256)))[1].tobytes()
        return len(jpg).to_bytes(4,'little')+jpg+alpha
    return bytes(4)+cv2.imencode('.jpg',cv2.cvtColor(rgb,cv2.COLOR_RGB2BGR),[cv2.IMWRITE_JPEG_QUALITY,94])[1].tobytes()

