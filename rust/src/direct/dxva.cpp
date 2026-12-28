#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <d3d11.h>
#include <d3d10.h>
#include <dxgi1_2.h>
#include <cstdio>
#include <mfapi.h>
#include <mfidl.h>
#include <mferror.h>
#include <wmcodecdsp.h>
#include <wrl/client.h>
#include <new>
#include "amd.hpp"
using Microsoft::WRL::ComPtr;
static thread_local char diagnostic[384];
static thread_local UINT vendor,model;
static int fail(const char* step,HRESULT hr){
    snprintf(diagnostic,sizeof(diagnostic),"%04X:%04X %s 0x%08X",vendor,model,step,static_cast<unsigned>(hr));
    return -1;
}
extern "C" const char* gpu_status(){ return diagnostic; }
#define CHECK(call) do { HRESULT resultCode=(call); if(FAILED(resultCode)) return fail(#call,resultCode); } while(false)

struct Decoder {
    AmdDecoder amd;
    bool com=false, mf=false;
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    ComPtr<IMFDXGIDeviceManager> manager;
    ComPtr<IMFTransform> transform;
    ComPtr<ID3D11Texture2D> staging;
    UINT w=0,h=0,sw=0,sh=0;
    LONGLONG pts=0;
    ~Decoder(){
        amd.close();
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
            if(!w || !h || w>1920 || h>1920 || w*h>1920*1088 || (w|h)&1) return fail("frame size",E_INVALIDARG);
            MFT_OUTPUT_STREAM_INFO info{};
            CHECK(transform->GetOutputStreamInfo(0,&info));
            return (info.dwFlags&(MFT_OUTPUT_STREAM_PROVIDES_SAMPLES|MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES))?0:fail("output allocation",E_NOTIMPL);
        }
        return fail("NV12 output type",MF_E_INVALIDMEDIATYPE);
    }
    int choose(UINT width,UINT height){
        ComPtr<IDXGIFactory1> factory;
        CHECK(CreateDXGIFactory1(IID_PPV_ARGS(&factory)));
        HRESULT last=DXGI_ERROR_UNSUPPORTED;
        SIZE_T best=0;
        for(UINT index=0;index<16;index++){
            ComPtr<IDXGIAdapter1> adapter;
            if(FAILED(factory->EnumAdapters1(index,&adapter))) break;
            DXGI_ADAPTER_DESC1 desc{};
            if(FAILED(adapter->GetDesc1(&desc)) || (desc.Flags&DXGI_ADAPTER_FLAG_SOFTWARE)) continue;
            ComPtr<ID3D11Device> candidate;
            ComPtr<ID3D11DeviceContext> ctx;
            last=D3D11CreateDevice(adapter.Get(),D3D_DRIVER_TYPE_UNKNOWN,nullptr,D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                nullptr,0,D3D11_SDK_VERSION,&candidate,nullptr,&ctx);
            if(FAILED(last)) continue;
            ComPtr<ID3D11VideoDevice> video;
            last=candidate.As(&video);
            if(FAILED(last))continue;
            D3D11_VIDEO_DECODER_DESC stream{};
            stream.Guid=D3D11_DECODER_PROFILE_H264_VLD_NOFGT;
            stream.SampleWidth=(width+15)&~15u;
            stream.SampleHeight=(height+15)&~15u;
            stream.OutputFormat=DXGI_FORMAT_NV12;
            UINT count=0;
            last=video->GetVideoDecoderConfigCount(&stream,&count);
            if((FAILED(last)||!count) && desc.VendorId!=0x1002)continue;
            if(device && ((vendor==0x1002 && desc.VendorId!=0x1002) ||
               (vendor==desc.VendorId && best>=desc.DedicatedVideoMemory) ||
               (vendor!=0x1002 && desc.VendorId!=0x1002 && best>=desc.DedicatedVideoMemory)))continue;
            best=desc.DedicatedVideoMemory;
            vendor=desc.VendorId;model=desc.DeviceId;
            device=candidate;context=ctx;
        }
        if(!device)return fail("D3D11 H264 NV12",FAILED(last)?last:DXGI_ERROR_UNSUPPORTED);
        snprintf(diagnostic,sizeof(diagnostic),"%04X:%04X D3D11",vendor,model);
        return 0;
    }
    int init(UINT width,UINT height){
        vendor=model=0;
        CHECK(CoInitializeEx(nullptr,COINIT_MULTITHREADED)); com=true;
        CHECK(MFStartup(MF_VERSION)); mf=true;
        if(choose(width,height)<0)return -1;
        ComPtr<ID3D10Multithread> lock;
        if(FAILED(context.As(&lock))) {CHECK(device.As(&lock));}
        lock->SetMultithreadProtected(TRUE);
        if(vendor==0x1002){
            if(amd.open(device.Get(),width,height)==0){
                snprintf(diagnostic,sizeof(diagnostic),"%04X:%04X AMD AMF H264",vendor,model);
                return 0;
            }
            amd.close();
        }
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
        CHECK(MFSetAttributeSize(type.Get(),MF_MT_FRAME_SIZE,width,height));
        CHECK(MFSetAttributeRatio(type.Get(),MF_MT_FRAME_RATE,30,1));
        CHECK(transform->SetInputType(0,type.Get(),0));
        if(format()<0) return -1;
        CHECK(transform->ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,0));
        CHECK(transform->ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM,0));
        snprintf(diagnostic,sizeof(diagnostic),"%04X:%04X MF DX11 %s",vendor,model,amd.reason);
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
           desc.Width>2048 || desc.Height>2048 || w*h*3/2>cap) return fail("NV12 surface",E_INVALIDARG);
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
        if(amd.component){
            int result=amd.push(data,n,dst,cap,size);
            if(result<0)fail(amd.reason,E_FAIL);
            return result;
        }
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
            if(FAILED(hr)||!frame) return fail("ProcessOutput",FAILED(hr)?hr:E_UNEXPECTED);
            result=read(frame.Get(),dst,cap,size);
            if(result<0) return -1;
        }
        return fail("output loop",E_UNEXPECTED);
    }
};
extern "C" Decoder* gpu_open(UINT width,UINT height){
    auto p=new(std::nothrow) Decoder();
    if(p && p->init(width,height)<0){delete p;return nullptr;}
    return p;
}
extern "C" int gpu_is_amd(Decoder* p){return p->amd.component?1:0;}
extern "C" void gpu_close(Decoder* p){delete p;}
extern "C" int gpu_push(Decoder* p,const BYTE* data,UINT n,BYTE* dst,UINT cap,UINT* size){
    return p->push(data,n,dst,cap,size);
}

#include <psapi.h>
#include <pdh.h>
#include <pdhmsg.h>
#include <vector>
#include <string>
#pragma comment(lib,"pdh.lib")
#pragma comment(lib,"psapi.lib")
static ULONGLONG ticks(FILETIME ft){return (ULONGLONG(ft.dwHighDateTime)<<32)|ft.dwLowDateTime;}
extern "C" void read_metrics(double* cpu,double* ram,double* gpu,double* decode){
    *decode=-1;
    static ULONGLONG wall=0,used=0;
    FILETIME a,b,k,u,now;
    GetSystemTimeAsFileTime(&now);
    if(GetProcessTimes(GetCurrentProcess(),&a,&b,&k,&u)){
        auto total=ticks(k)+ticks(u);
        if(wall && ticks(now)>wall)*cpu=100.0*(total-used)/(ticks(now)-wall)/GetActiveProcessorCount(ALL_PROCESSOR_GROUPS);
        wall=ticks(now);used=total;
    }
    PROCESS_MEMORY_COUNTERS_EX mem{};
    if(GetProcessMemoryInfo(GetCurrentProcess(),(PROCESS_MEMORY_COUNTERS*)&mem,sizeof(mem))) *ram=mem.PrivateUsage/1048576.;
    static PDH_HQUERY query=nullptr;
    static PDH_HCOUNTER engine=nullptr;
    *gpu=-1;
    if(!query){
        if(PdhOpenQueryW(nullptr,0,&query)!=ERROR_SUCCESS)return;
        if(PdhAddEnglishCounterW(query,L"\\GPU Engine(*)\\Utilization Percentage",0,&engine)!=ERROR_SUCCESS)return;
        PdhCollectQueryData(query);return;
    }
    if(!engine || PdhCollectQueryData(query)!=ERROR_SUCCESS)return;
    DWORD bytes=0,count=0;
    if(PdhGetFormattedCounterArrayW(engine,PDH_FMT_DOUBLE,&bytes,&count,nullptr)!=PDH_MORE_DATA || bytes>8388608)return;
    std::vector<BYTE> data(bytes);
    auto items=reinterpret_cast<PDH_FMT_COUNTERVALUE_ITEM_W*>(data.data());
    if(PdhGetFormattedCounterArrayW(engine,PDH_FMT_DOUBLE,&bytes,&count,items)!=ERROR_SUCCESS)return;
    auto prefix=L"pid_"+std::to_wstring(GetCurrentProcessId())+L"_";
    for(DWORD i=0;i<count;i++){
        auto &v=items[i];
        if(v.FmtValue.CStatus>1||wcsncmp(v.szName,prefix.c_str(),prefix.size())!=0)continue;
        const double value=v.FmtValue.doubleValue;
        if(value>*gpu)*gpu=value;
        if((wcsstr(v.szName,L"engtype_VideoDecode")||wcsstr(v.szName,L"engtype_Video Decode")||
            wcsstr(v.szName,L"engtype_Video Codec")||wcsstr(v.szName,L"engtype_VideoCodec"))&&value>*decode)*decode=value;
    }
}
