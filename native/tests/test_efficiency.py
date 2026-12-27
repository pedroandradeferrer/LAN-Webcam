import sys,unittest
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from unittest.mock import Mock
import numpy as np
from media import Effects

class Efficiency(unittest.TestCase):
    def test_adaptive_mask(self):
        fx=Effects()
        fx.segment=Mock(return_value=np.full((256,256),128,np.uint8))
        x=np.zeros((720,1280,3),np.uint8)
        _,first=fx.render(x,2,True,1,now=0)
        png=fx.png
        x[:,:]=4
        preview,second=fx.render(x,2,True,1,preview=False,now=.033)
        self.assertIsNone(preview)
        self.assertNotEqual(first,second)
        self.assertIs(png,fx.png)
        self.assertEqual(fx.segment.call_count,1)
        fx.render(x,2,True,1,now=.066)
        x[:128,:128]=255
        fx.render(x,2,True,1,now=.099)
        fx.render(x,2,True,2,now=.1)
        fx.render(x[:400],2,True,2,now=.11)
        self.assertEqual(fx.segment.call_count,5)
        fx.close()
        self.assertIsNone(fx.png)
        self.assertIsNone(fx.probe)
