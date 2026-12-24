import sys,pathlib
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parents[1]))
from media import Effects, encode
import cv2,numpy as np
image=cv2.cvtColor(cv2.imread(sys.argv[1]),cv2.COLOR_BGR2RGB)
fx=Effects()
assert fx.process(image,0) is image
blur=fx.process(image,1)
assert blur.shape==image.shape and np.any(blur!=image)
cut=fx.process(image,2)
packet=encode(cut)
n=int.from_bytes(packet[:4],"little")
alpha=cv2.imdecode(np.frombuffer(packet[4+n:],dtype='uint8'),0)
assert alpha[118,120]>200 and alpha[35,184]<10
print('Original, blur e recorte com transparência OK')
fx.close()
