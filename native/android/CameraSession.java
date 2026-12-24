package br.lanwebcam.studio;
import java.util.*;
import org.webrtc.*;
import org.webrtc.PeerConnection.*;
final class CameraSession implements PeerConnection.Observer,SdpObserver,CameraVideoCapturer.CameraEventsHandler {
 final CameraService service;
 PeerConnectionFactory factory;
 PeerConnection pc;
 Lens camera;
 StandardCamera standard;
 AudioSource audio;
 AudioTrack mic;
 EglBase egl;
 VideoSource source;
 VideoTrack track;
 SurfaceTextureHelper helper;
 RtpSender sender;
 int target=10000;
 boolean answered=false;
 volatile boolean closed=false;
 final List<IceCandidate> pending=new ArrayList<>();
 CameraSession(CameraService s){service=s;}
 void start(boolean front)throws Exception{
   egl=EglBase.create();
   factory=PeerConnectionFactory.builder()
    .setVideoEncoderFactory(new DefaultVideoEncoderFactory(egl.getEglBaseContext(),true,true))
    .setVideoDecoderFactory(new DefaultVideoDecoderFactory(egl.getEglBaseContext())).createPeerConnectionFactory();
   RTCConfiguration cfg=new RTCConfiguration(Collections.emptyList());
   cfg.tcpCandidatePolicy=TcpCandidatePolicy.DISABLED;
   cfg.disableIPv6OnWifi=true;
   pc=factory.createPeerConnection(cfg,this);
   helper=SurfaceTextureHelper.create("Capture",egl.getEglBaseContext());
   source=factory.createVideoSource(false);
   openCapture(service.manual,null,front);
   track=factory.createVideoTrack("camera",source);
   sender=pc.addTrack(track,Collections.singletonList("lan"));
   if(service.microphone){
     audio=factory.createAudioSource(new MediaConstraints());
     mic=factory.createAudioTrack("phoneMic",audio);
     pc.addTrack(mic,Collections.singletonList("lan"));
   }
   pc.createOffer(this,new MediaConstraints());
 }
 void openCapture(boolean manual,String id,boolean front)throws Exception{
   if(manual){
     camera=new Lens(service,helper,source);
     if(id==null)camera.start(front);else camera.open(id);
   }else{
     standard=new StandardCamera(this);
     standard.start(front,id);
   }
 }
 void mode(boolean manual)throws Exception{
   if(manual==service.manual||closed)return;
   if(standard!=null&&standard.switching){service.send("type","unsupported");return;}
   String id=standard!=null?standard.lenses.get(standard.lens):camera.id;
   if(standard!=null){standard.close();standard=null;}
   if(camera!=null){camera.close();camera=null;}
   try{openCapture(manual,id,service.front);service.manual=manual;}
   catch(Exception error){
     if(standard!=null){standard.close();standard=null;}
     if(camera!=null){camera.close();camera=null;}
     openCapture(service.manual,id,service.front);
     service.send("type","unsupported");
   }
   Main.report(manual==service.manual?(manual?"Modo manual ativo":"Modo automático ativo"):"Não foi possível mudar de modo.");
 }
 void post(Runnable task){service.h.post(()->{if(!closed)task.run();});}
 void fail(String text){post(()->service.fail(text));}
 public void onCreateSuccess(SessionDescription s){
   post(()->{service.send("type","offer","sdp",s.description);pc.setLocalDescription(this,s);});
 }
 void answer(String s){pc.setRemoteDescription(this,new SessionDescription(SessionDescription.Type.ANSWER,s));}
 public void onSetSuccess(){post(()->{
   if(pc.getRemoteDescription()!=null){
     if(!answered){answered=true;rate(target);}
     for(IceCandidate c:pending)pc.addIceCandidate(c);
     pending.clear();
   }
 });}
 void ice(String text){
   IceCandidate c=new IceCandidate("0",0,text);
   if(answered)pc.addIceCandidate(c);else pending.add(c);
 }
 void rate(int kbps){
   target=kbps;
   if(!answered)return;
   pc.setBitrate(null,Math.min(6000,kbps)*1000,kbps*1000);
   RtpParameters p=sender.getParameters();
   p.degradationPreference=RtpParameters.DegradationPreference.MAINTAIN_RESOLUTION;
   for(RtpParameters.Encoding enc:p.encodings)enc.maxBitrateBps=kbps*1000;
   if(!sender.setParameters(p))service.send("type","unsupported");
 }
 public void onIceCandidate(IceCandidate c){
   if(c.sdp.contains(" typ host"))post(()->service.send("type","ice","candidate",c.sdp));
 }
 public void onIceConnectionChange(IceConnectionState s){
   if(s==IceConnectionState.CONNECTED||s==IceConnectionState.COMPLETED)post(()->{service.retries=0;Main.report("Transmitindo • Pode bloquear a tela.");});
   if(s==IceConnectionState.FAILED)post(()->service.lost(service.ws));
 }
 public void onCreateFailure(String s){fail("Erro na oferta de vídeo.");}
 public void onSetFailure(String s){fail("Perfil de vídeo incompatível.");}
 public void onCameraError(String s){fail("Erro na câmera: "+s);}
 public void onCameraDisconnected(){fail("Câmera desconectada.");}
 public void onCameraFreezed(String s){fail("A câmera parou de responder.");}
 public void onCameraOpening(String s){}
 public void onFirstFrameAvailable(){}
 public void onCameraClosed(){}
 public void onSignalingChange(SignalingState s){}
 public void onIceConnectionReceivingChange(boolean b){}
 public void onIceGatheringChange(IceGatheringState s){}
 public void onIceCandidatesRemoved(IceCandidate[] c){}
 public void onAddStream(MediaStream s){}
 public void onRemoveStream(MediaStream s){}
 public void onDataChannel(DataChannel c){}
 public void onRenegotiationNeeded(){}
 void close(){
   closed=true;
   if(standard!=null)standard.close();
   if(camera!=null)camera.close();
   if(pc!=null)pc.dispose();
   if(mic!=null)mic.dispose();
   if(audio!=null)audio.dispose();
   if(track!=null)track.dispose();
   if(source!=null)source.dispose();
   if(helper!=null)helper.dispose();
   if(factory!=null)factory.dispose();
   if(egl!=null)egl.release();
 }
}

