#pragma once
#include "core/Factory.h"
#include "components/VideoDecoderUVD.h"
#include "components/ComponentCaps.h"

// Driver only. Never load a DLL from the download directory or PATH.
struct AmdDecoder {
    HMODULE library=nullptr;
    amf::AMFContextPtr context;
    amf::AMFComponentPtr component;
    char reason[96]="";
    amf_pts next=0;
    ~AmdDecoder(){close();}
    void close(){
        if(component){component->Terminate();component.Release();}
        if(context){context->Terminate();context.Release();}
        if(library){FreeLibrary(library);library=nullptr;}
    }
    int error(const char* stage,int code){
        snprintf(reason,sizeof(reason),"AMF %s (%d)",stage,code);
        return -1;
    }
    int open(ID3D11Device* device,UINT width,UINT height){
        library=LoadLibraryExW(AMF_DLL_NAME,nullptr,LOAD_LIBRARY_SEARCH_SYSTEM32);
        if(!library)return error("driver",GetLastError());
        auto init=reinterpret_cast<AMFInit_Fn>(GetProcAddress(library,AMF_INIT_FUNCTION_NAME));
        amf::AMFFactory* factory=nullptr;
        if(!init)return error("AMFInit",GetLastError());
        auto r=init(AMF_FULL_VERSION,&factory);
        if(r!=AMF_OK||!factory)return error("version",r);
        r=factory->CreateContext(&context);
        if(r!=AMF_OK||!context)return error("context",r);
        r=context->InitDX11(device);
        if(r!=AMF_OK)return error("device",r);
        r=factory->CreateComponent(context,AMFVideoDecoderUVD_H264_AVC,&component);
        if(r!=AMF_OK||!component)return error("H264",r);
        amf::AMFCapsPtr caps;
        r=component->GetCaps(&caps);
        if(r!=AMF_OK||!caps)return error("caps",r);
        if(caps->GetAccelerationType()!=amf::AMF_ACCEL_HARDWARE)
            return error("no hardware",caps->GetAccelerationType());
        component->SetProperty(AMF_VIDEO_DECODER_LOW_LATENCY,true);
        component->SetProperty(AMF_VIDEO_DECODER_REORDER_MODE,static_cast<amf_int64>(AMF_VIDEO_DECODER_MODE_LOW_LATENCY));
        component->SetProperty(AMF_VIDEO_DECODER_FRAME_RATE,30.0);
        r=component->Init(amf::AMF_SURFACE_NV12,width,height);
        if(r!=AMF_OK)return error("init",r);
        return 0;
    }
    int output(BYTE* dst,UINT cap,UINT* size){
        amf::AMFDataPtr data;
        auto r=component->QueryOutput(&data);
        if(r==AMF_REPEAT || (r==AMF_OK && !data))return 0;
        if(r!=AMF_OK||!data)return error("output",r);
        amf::AMFSurfacePtr frame(data);
        if(!frame || frame->GetFormat()!=amf::AMF_SURFACE_NV12 ||
           frame->GetMemoryType()!=amf::AMF_MEMORY_DX11)return error("surface",-1);
        r=frame->Convert(amf::AMF_MEMORY_HOST);
        if(r!=AMF_OK||frame->GetPlanesCount()!=2)return error("read",r);
        auto y=frame->GetPlaneAt(0);
        if(!y)return error("luma",-1);
        int w=y->GetWidth(),h=y->GetHeight();
        if(w<=0||h<=0||w>1920||h>1920||((w|h)&1)||UINT(w*h*3/2)>cap)return error("size",-1);
        for(int n=0;n<2;n++){
            auto plane=frame->GetPlaneAt(n);
            if(!plane||!plane->GetNative())return error("plane",n);
            const int rows=n?h/2:h;
            const int pitch=plane->GetHPitch();
            const int x=plane->GetOffsetX(),top=plane->GetOffsetY();
            if(x<0||top<0||x>2048||top>2048||pitch<w+x*(n+1)||pitch>65536||
               plane->GetVPitch()<top+rows)return error("stride",n);
            auto src=static_cast<const BYTE*>(plane->GetNative())+top*pitch+x*(n+1);
            for(int row=0;row<rows;row++,dst+=w)memcpy(dst,src+row*pitch,w);
        }
        size[0]=w;size[1]=h;
        return 1;
    }
    int push(const BYTE* bytes,UINT len,BYTE* dst,UINT cap,UINT* size){
        amf::AMFBufferPtr input;
        auto r=context->AllocBuffer(amf::AMF_MEMORY_HOST,len,&input);
        if(r!=AMF_OK||!input||!input->GetNative())return error("buffer",r);
        memcpy(input->GetNative(),bytes,len);
        input->SetPts(next);input->SetDuration(333333);next+=333333;
        int ready=0;
        for(int i=0;i<5;i++){
            r=component->SubmitInput(input);
            if(r!=AMF_INPUT_FULL)break;
            int got=output(dst,cap,size);
            if(got<0)return -1;
            if(got)ready=1;else Sleep(1);
        }
        if(r!=AMF_OK&&r!=AMF_NEED_MORE_INPUT)return error("submit",r);
        // Keep only the latest complete surface; never spin waiting for the GPU.
        for(int i=0;i<4;i++){
            int got=output(dst,cap,size);
            if(got<0)return -1;
            if(!got)break;
            ready=1;
        }
        return ready;
    }
};
