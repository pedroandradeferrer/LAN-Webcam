package br.lanwebcam.studio;

import org.json.*;
import org.webrtc.*;
import java.util.*;

final class StandardCamera implements CapturerObserver {
  final CameraSession owner;
  final Camera2Enumerator devices;
  final CapturerObserver sink;
  final Map<String,String> lenses=new LinkedHashMap<>();
  final Set<String> profiles=new LinkedHashSet<>();
  CameraVideoCapturer capturer;
  String lens,profile;
  volatile int width,height;
  boolean switching;

  StandardCamera(CameraSession session){
    owner=session;
    devices=new Camera2Enumerator(owner.service);
    sink=owner.source.getCapturerObserver();
    for(String id:devices.getDeviceNames()){
      if(devices.isFrontFacing(id))lenses.put("Frontal "+id,id);
      else if(devices.isBackFacing(id))lenses.put("Traseira "+id,id);
    }
  }

  void start(boolean front,String id){
    lens=lenses.keySet().stream().filter(k->id==null?k.startsWith(front?"Frontal":"Traseira"):id.equals(lenses.get(k))).findFirst().orElseThrow(IllegalStateException::new);
    capturer=devices.createCapturer(lenses.get(lens),owner);
    capturer.initialize(owner.helper,owner.service,this);
    formats();
    int h=profile.equals("720p30")?720:1080;
    capturer.startCapture(h*16/9,h,30);
  }

  void formats(){
    profiles.clear();
    var formats=devices.getSupportedFormats(lenses.get(lens));
    if(formats!=null)for(var f:formats){
      if(f.width==1920&&f.height==1080)profiles.add("1080p30");
      if(f.width==1280&&f.height==720)profiles.add("720p30");
    }
    profile=profiles.contains("1080p30")?"1080p30":"720p30";
  }

  void change(String key,String value){
    if(switching)return;
    if(key.equals("profile")&&profiles.contains(value)){
      profile=value;
      int h=value.equals("1080p30")?1080:720;
      capturer.changeCaptureFormat(h*16/9,h,30);
      publish();
    }else if(key.equals("lens")&&lenses.containsKey(value)&&!lens.equals(value)){
      switching=true;
      capturer.switchCamera(new CameraVideoCapturer.CameraSwitchHandler(){
        public void onCameraSwitchDone(boolean front){owner.post(()->{
          lens=value;switching=false;formats();
          if(profiles.contains(profile))change("profile",profile);
          else publish();
        });}
        public void onCameraSwitchError(String error){owner.post(()->{
          switching=false;owner.service.send("type","unsupported");
        });}
      },lenses.get(value));
    }
  }

  void publish(){
    if(owner.standard!=this)return;
    try{
      JSONObject options=new JSONObject().put("lens",new JSONArray(lenses.keySet()));
      if(!profiles.isEmpty())options.put("profile",new JSONArray(profiles));
      JSONObject values=new JSONObject().put("lens",lens).put("profile",profile)
        .put("capture","WebRTC "+width+" × "+height);
      owner.service.send("type","controls","mode","auto","options",options.toString(),"values",values.toString());
    }catch(JSONException e){owner.fail("Erro nos controles da câmera.");}
  }
  public void onCapturerStarted(boolean ok){sink.onCapturerStarted(ok);}
  public void onCapturerStopped(){sink.onCapturerStopped();}
  public void onFrameCaptured(VideoFrame frame){
    int w=frame.getBuffer().getWidth(),h=frame.getBuffer().getHeight();
    if(w!=width||h!=height){width=w;height=h;owner.post(this::publish);}
    sink.onFrameCaptured(frame);
  }
  void close(){
    if(capturer==null)return;
    try{capturer.stopCapture();}catch(InterruptedException e){Thread.currentThread().interrupt();}
    capturer.dispose();
  }
}

