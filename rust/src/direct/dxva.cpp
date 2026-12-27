#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <d3d11.h>
#include <d3d10.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mferror.h>
#include <wmcodecdsp.h>
#include <wrl/client.h>
#include <new>
using Microsoft::WRL::ComPtr;
#define CHECK(call) do { if(FAILED(call)) return -1; } while(false)

struct Decoder {
    bool com=false, mf=false;
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    ComPtr<IMFDXGIDeviceManager> manager;
    ComPtr<IMFTransform> transform;
    ComPtr<ID3D11Texture2D> staging;
    UINT w=0,h=0,sw=0,sh=0;
    LONGLONG pts=0;
    ~Decoder(){
        if(transform) transform->ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH,0);
        transform.Reset(); staging.Reset(); manager.Reset(); context.Reset(); device.Reset();
        if(mf) MFShutdown();
        if(com) CoUninitialize();
    }
    int format(){
        for(DWORD i=0;i<64;i++){
            ComPtr<IMFMediaType> type;
            CHECK(transform->GetOutputAvailableType(0,i,&type));
            GUID id;
            CHECK(type->GetGUID(MF_MT_SUBTYPE,&id));
            if(id!=MFVideoFormat_NV12) continue;
            CHECK(transform->SetOutputType(0,type.Get(),0));
            CHECK(MFGetAttributeSize(type.Get(),MF_MT_FRAME_SIZE,&w,&h));
            if(!w || !h || w>1920 || h>1920 || w*h>1920*1088 || (w|h)&1) return -1;
            MFT_OUTPUT_STREAM_INFO info{};
            CHECK(transform->GetOutputStreamInfo(0,&info));
            return (info.dwFlags&MFT_OUTPUT_STREAM_PROVIDES_SAMPLES)?0:-1;
        }
        return -1;
    }
    int init(){
        CHECK(CoInitializeEx(nullptr,COINIT_MULTITHREADED)); com=true;
        CHECK(MFStartup(MF_VERSION)); mf=true;
        CHECK(D3D11CreateDevice(nullptr,D3D_DRIVER_TYPE_HARDWARE,nullptr,D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            nullptr,0,D3D11_SDK_VERSION,&device,nullptr,&context));
        ComPtr<ID3D10Multithread> lock;
        CHECK(device.As(&lock)); lock->SetMultithreadProtected(TRUE);
        UINT token;
        CHECK(MFCreateDXGIDeviceManager(&token,&manager));
        CHECK(manager->ResetDevice(device.Get(),token));
        CHECK(CoCreateInstance(CLSID_CMSH264DecoderMFT,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&transform)));
        CHECK(transform->ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER,reinterpret_cast<ULONG_PTR>(manager.Get())));
        ComPtr<IMFAttributes> attrs;
        if(SUCCEEDED(transform->GetAttributes(&attrs))) attrs->SetUINT32(MF_LOW_LATENCY,TRUE);
        ComPtr<IMFMediaType> type;
        CHECK(MFCreateMediaType(&type));
        CHECK(type->SetGUID(MF_MT_MAJOR_TYPE,MFMediaType_Video));
        CHECK(type->SetGUID(MF_MT_SUBTYPE,MFVideoFormat_H264));
        CHECK(type->SetUINT32(MF_MT_INTERLACE_MODE,MFVideoInterlace_Progressive));
        CHECK(MFSetAttributeSize(type.Get(),MF_MT_FRAME_SIZE,1280,720));
        CHECK(MFSetAttributeRatio(type.Get(),MF_MT_FRAME_RATE,30,1));
        CHECK(transform->SetInputType(0,type.Get(),0));
        if(format()<0) return -1;
        CHECK(transform->ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,0));
        CHECK(transform->ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM,0));
        return 0;
    }
    int read(IMFSample* sample,BYTE* dst,UINT cap,UINT* size){
        ComPtr<IMFMediaBuffer> buf;
        CHECK(sample->GetBufferByIndex(0,&buf));
        ComPtr<IMFDXGIBuffer> surface;
        CHECK(buf.As(&surface));
        ComPtr<ID3D11Texture2D> texture;
        CHECK(surface->GetResource(IID_PPV_ARGS(&texture)));
        UINT sub;
        CHECK(surface->GetSubresourceIndex(&sub));
        D3D11_TEXTURE2D_DESC desc{};
        texture->GetDesc(&desc);
        if(desc.Format!=DXGI_FORMAT_NV12 || desc.Width<w || desc.Height<h ||
           desc.Width>2048 || desc.Height>2048 || w*h*3/2>cap) return -1;
        if(!staging || desc.Width!=sw || desc.Height!=sh){
            staging.Reset(); sw=desc.Width; sh=desc.Height;
            desc.Usage=D3D11_USAGE_STAGING; desc.CPUAccessFlags=D3D11_CPU_ACCESS_READ;
            desc.MiscFlags=desc.BindFlags=0; desc.ArraySize=1;
            CHECK(device->CreateTexture2D(&desc,nullptr,&staging));
        }
        context->CopySubresourceRegion(staging.Get(),0,0,0,0,texture.Get(),sub,nullptr);
        D3D11_MAPPED_SUBRESOURCE map{};
        CHECK(context->Map(staging.Get(),0,D3D11_MAP_READ,0,&map));
        auto src=static_cast<const BYTE*>(map.pData);
        for(UINT y=0;y<h+h/2;y++)
            memcpy(dst+y*w,src+(y<h?y:sh+y-h)*map.RowPitch,w);
        context->Unmap(staging.Get(),0);
        size[0]=w;size[1]=h;
        return 1;
    }
    int push(const BYTE* data,UINT n,BYTE* dst,UINT cap,UINT* size){
        ComPtr<IMFSample> sample;
        ComPtr<IMFMediaBuffer> buf;
        CHECK(MFCreateSample(&sample));
        CHECK(MFCreateMemoryBuffer(n,&buf));
        BYTE* ptr;
        CHECK(buf->Lock(&ptr,nullptr,nullptr));
        memcpy(ptr,data,n); CHECK(buf->Unlock());
        CHECK(buf->SetCurrentLength(n)); CHECK(sample->AddBuffer(buf.Get()));
        CHECK(sample->SetSampleTime(pts)); CHECK(sample->SetSampleDuration(333333)); pts+=333333;
        CHECK(transform->ProcessInput(0,sample.Get(),0));
        int result=0;
        for(int i=0;i<8;i++){
            MFT_OUTPUT_DATA_BUFFER out{};
            DWORD flags=0;
            auto hr=transform->ProcessOutput(0,1,&out,&flags);
            if(out.pEvents) out.pEvents->Release();
            ComPtr<IMFSample> frame; frame.Attach(out.pSample);
            if(hr==MF_E_TRANSFORM_NEED_MORE_INPUT) return result;
            if(hr==MF_E_TRANSFORM_STREAM_CHANGE){if(format()<0)return -1; continue;}
            if(FAILED(hr)||!frame) return -1;
            result=read(frame.Get(),dst,cap,size);
            if(result<0) return -1;
        }
        return -1;
    }
};
extern "C" Decoder* gpu_open(){
    auto p=new(std::nothrow) Decoder();
    if(p && p->init()<0){delete p;return nullptr;}
    return p;
}
extern "C" void gpu_close(Decoder* p){delete p;}
extern "C" int gpu_push(Decoder* p,const BYTE* data,UINT n,BYTE* dst,UINT cap,UINT* size){
    return p->push(data,n,dst,cap,size);
}
