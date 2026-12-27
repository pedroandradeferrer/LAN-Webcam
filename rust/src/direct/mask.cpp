#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Storage.Streams.h>
#include <winrt/Windows.AI.MachineLearning.h>
#include <algorithm>
#include <memory>
using namespace winrt;
using namespace Windows::Storage::Streams;
using namespace Windows::AI::MachineLearning;

struct Segment {
    LearningModelSession session{nullptr};
    hstring input,output;
    void load(const uint8_t* bytes,uint32_t n,bool gpu){
        InMemoryRandomAccessStream stream;
        DataWriter writer(stream);
        writer.WriteBytes(array_view<const uint8_t>(bytes,bytes+n));
        writer.StoreAsync().get();
        writer.DetachStream();
        stream.Seek(0);
        auto model=LearningModel::LoadFromStream(RandomAccessStreamReference::CreateFromStream(stream));
        input=model.InputFeatures().GetAt(0).Name();
        output=model.OutputFeatures().GetAt(0).Name();
        session=LearningModelSession(model,LearningModelDevice(gpu?LearningModelDeviceKind::DirectXHighPerformance:LearningModelDeviceKind::Cpu));
    }
};
extern "C" Segment* segment_open(const uint8_t* data,uint32_t n,int gpu) noexcept {
    try {init_apartment(apartment_type::multi_threaded);} catch(...){return nullptr;}
    try{
        auto p=std::make_unique<Segment>();
        p->load(data,n,gpu!=0);
        return p.release();
    }catch(...){uninit_apartment();return nullptr;}
}
extern "C" void segment_close(Segment* p) noexcept {delete p;uninit_apartment();}
extern "C" int segment_run(Segment* p,const float* rgb,float* alpha) noexcept {
    try{
        LearningModelBinding binding(p->session);
        int64_t dims[]={1,3,256,256};
        auto tensor=TensorFloat::CreateFromArray(dims,array_view<const float>(rgb,rgb+196608));
        binding.Bind(p->input,tensor);
        auto result=p->session.Evaluate(binding,L"");
        auto mask=result.Outputs().Lookup(p->output).as<TensorFloat>().GetAsVectorView();
        return mask.GetMany(0,array_view<float>(alpha,alpha+65536))==65536;
    }catch(...){return 0;}
}
