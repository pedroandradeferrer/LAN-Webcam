import sys,unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
import cv2,numpy as np
from media import Effects,Matte


class Buffers(unittest.TestCase):
    def test_full_output_and_private_preview(self):
        fx=Effects()
        try:
            for h,w in [(1080,1920),(1920,1080)]:
                x=np.full((h,w,3),(200,60,20),np.uint8)
                a,packet=fx.render(x,0,True,1)
                scratch=fx.bgr
                fx.render(np.zeros_like(x),0,True,1)
                self.assertIs(scratch,fx.bgr)
                self.assertEqual(max(a.shape),960)
                self.assertEqual(int(a[0,0,0]),200)
                out=cv2.imdecode(np.frombuffer(packet[4:],np.uint8),1)
                self.assertEqual(out.shape,x.shape)
                self.assertAlmostEqual(int(out[0,0,2]),200,delta=4)
            self.assertIsNone(fx.render(x,0,False,1)[1])
            self.assertIsNone(fx.bgr)
        finally:fx.close()

    def test_stability_and_fast_motion(self):
        m=Matte()
        x=np.zeros((256,256,3),np.uint8)
        p=np.full(x.shape[:2],.5,np.float32)
        first=m.refine(p,x)
        second=m.refine(p+.04,x)
        raw=Matte().refine(p+.04,x)
        self.assertLess(cv2.absdiff(first,second).mean(),cv2.absdiff(first,raw).mean())
        self.assertEqual(m.refine(p*2,x).min(),255)
        self.assertEqual(m.refine(p*0,x).max(),0)

    def test_contrast_edge(self):
        p=np.zeros((256,256),np.float32)
        p[:,128:]=1
        x=np.repeat((255*p).astype(np.uint8)[:,:,None],3,axis=2)
        mask=Matte().refine(p,x)
        old=cv2.GaussianBlur(x[:,:,0],(5,5),1)
        self.assertLess(cv2.absdiff(mask,x[:,:,0]).mean(),cv2.absdiff(old,x[:,:,0]).mean())

    def test_mask_protocol_and_reset(self):
        fx=Effects()
        try:
            x=np.zeros((720,1280,3),np.uint8)
            preview,packet=fx.render(x,2,True,1)
            n=int.from_bytes(packet[:4],'little')
            self.assertGreater(n,0)
            mask=cv2.imdecode(np.frombuffer(packet[4+n:],np.uint8),0)
            self.assertEqual(mask.shape,(256,256))
            np.testing.assert_array_equal(preview[:,:,3],cv2.resize(mask,(960,540)))
            fx.reset()
            self.assertIsNone(fx.matte.previous)
            self.assertIsNone(fx.bgr)
        finally:fx.close()
