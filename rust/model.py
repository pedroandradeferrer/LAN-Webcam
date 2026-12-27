"""Build-time conversion of the bundled selfie model. The receiver uses Windows ML."""
from pathlib import Path
import numpy as np
import tflite
from onnx import TensorProto, helper as H, numpy_helper, checker, save

source = Path("../native/assets/selfie.tflite").read_bytes()
model = tflite.Model.GetRootAsModel(source, 0)
g = model.Subgraphs(0)
nodes, constants, values = [], [], {}
def const(name, arr):
    constants.append(numpy_helper.from_array(np.ascontiguousarray(arr), name))
    return name

def shape(i):
    return [int(n) for n in g.Tensors(i).ShapeAsNumpy()]

def data(i):
    tensor = g.Tensors(i)
    dtype = {0:np.float32,1:np.float16}[tensor.Type()]
    return np.frombuffer(model.Buffers(tensor.Buffer()).DataAsNumpy(),dtype).astype(np.float32).reshape(shape(i))

def node(kind, args, out, **kw):
    nodes.append(H.make_node(kind,args,[out],**kw))
    return out

def name(i):
    return 'v'+str(i)

const('scales',np.array([1,1,2,2],np.float32))
const('roi',np.array([],np.float32))
for j in range(g.OperatorsLength()):
    op=g.Operators(j)
    code=model.OperatorCodes(op.OpcodeIndex()).BuiltinCode()
    args=list(op.InputsAsNumpy())
    idx=op.Outputs(0)
    x,y=name(args[0]),name(idx)
    if code==6:
        values[idx]=data(args[0])
    elif code in (3,4,32):
        w=values[args[1]]
        b=values[args[2]]
        stride=shape(idx)[1]//shape(args[0])[1] if code==32 else shape(args[0])[1]//shape(idx)[1]
        if code==32:
            assert model.OperatorCodes(op.OpcodeIndex()).CustomCode()==b'Convolution2DTransposeBias'
        w=w.transpose((3,0,1,2) if code in (4,32) else (0,3,1,2))
        pad=max(0,(shape(idx)[1]-1)*stride+w.shape[2]-shape(args[0])[1]) if code!=32 else 0
        node('ConvTranspose' if code==32 else 'Conv',[x,const(y+'w',w),const(y+'b',b)],y,
             group=w.shape[0] if code==4 else 1,strides=[stride]*2,pads=[pad//2]*2+[pad-pad//2]*2)
    elif code==117:
        gate=node('HardSigmoid',[x],y+'gate',alpha=1/6,beta=0.5)
        node('Mul',[x,gate],y)
    elif code==23:
        assert shape(idx)[1]==shape(args[0])[1]*2
        node('Resize',[x,'roi','scales'],y,mode='linear',coordinate_transformation_mode='half_pixel')
    elif code in (0,18):
        node('Add' if code==0 else 'Mul',list(map(name,args)),y)
    else:
        node({1:'GlobalAveragePool',14:'Sigmoid',19:'Relu'}[code],[x],y)
def spec(i):
    n,h,w,c=shape(i)
    return H.make_tensor_value_info(name(i),TensorProto.FLOAT,[n,c,h,w])
graph=H.make_graph(nodes,'Selfie',[spec(g.Inputs(0))],[spec(g.Outputs(0))],constants)
out=H.make_model(graph,opset_imports=[H.make_opsetid('',11)],ir_version=6)
checker.check_model(out,full_check=True)
save(out,'selfie.onnx')
