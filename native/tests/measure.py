"""Run each version in a fresh Windows process. No sender, Qt or network."""
import sys,time,statistics,pathlib
sys.path.insert(0,str(pathlib.Path(sys.argv[1]).resolve()))
import guard
guard.protect()
from media import Effects,encode,ASSETS
import av,cv2

def measure():
    fx=Effects()
    img=cv2.resize(cv2.imread(str(ASSETS/'icon.png')),(1920,1080))
    frame=av.VideoFrame.from_ndarray(img,format='bgr24').reformat(format='yuv420p')
    del img
    try:
        for mode in (0,2,1,2,0):
            samples=[]
            start=time.perf_counter()
            for _ in range(90):
                if hasattr(fx,'render'):
                    preview,packet=fx.render(frame.to_ndarray(format='bgr24'),mode,True,0)
                else:
                    preview=fx.process(frame.to_ndarray(format='rgb24'),mode)
                    packet=encode(preview)
                assert packet and preview.size
                samples.append(guard.usage()/guard.MIB)
            print('MEDIA',sys.argv[1],mode,'median MiB',round(statistics.median(samples),1),
                  'ms/frame',round((time.perf_counter()-start)*1000/90,2))
            assert max(samples)<guard.SOFT/guard.MIB
    finally:fx.close()

measure()
