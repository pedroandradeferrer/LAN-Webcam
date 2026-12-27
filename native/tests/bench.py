"""Compare work per frame on a fixed 30 fps input timeline without sleeping."""
import sys,time,statistics,pathlib,os
sys.path.insert(0,str(pathlib.Path(sys.argv[1]).resolve()))
os.environ['OPENBLAS_NUM_THREADS']='1'
import guard
guard.protect()
from media import Effects,ASSETS
import av,cv2
fx=Effects()
image=cv2.resize(cv2.imread(str(ASSETS/'icon.png')),(1920,1080))
frame=av.VideoFrame.from_ndarray(image,format='bgr24').reformat(format='yuv420p')
del image
for run,(mode,moving,visible) in enumerate([(0,False,True),(2,False,True),(2,True,True),(2,False,False),(0,False,False)]):
    samples=[]
    for i in range(150):
        if i==30:
            start=time.process_time()
            count=getattr(fx,'segmentation_count',0)
        img=frame.to_ndarray(format='bgr24')
        if moving:
            a=(i*32)%1600
            img[300:600,a:a+200]=255
        if hasattr(fx,'segmentation_count'):
            preview,packet=fx.render(img,mode,True,run,preview=visible and i%2==0,now=i/30)
        else:
            preview,packet=fx.render(img,mode,True,run)
        assert packet and bool(int.from_bytes(packet[:4],'little'))==bool(mode)
        if i>=30:samples.append(guard.usage()/guard.MIB)
        del img,preview,packet
    print('BENCH',sys.argv[1],mode,moving,visible,'cpu_ms',round((time.process_time()-start)*1000/120,2),
          'median_mib',round(statistics.median(samples),1),'peak_sample',round(max(samples),1),
          'calls',getattr(fx,'segmentation_count',-1)-count)
    assert max(samples)<guard.SOFT/guard.MIB
fx.close()
