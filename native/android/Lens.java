package br.lanwebcam.studio;
import android.graphics.*;
import android.hardware.camera2.*;
import android.util.*;
import android.util.Size;
import android.view.*;
import java.util.*;
import org.json.*;
import org.webrtc.*;

final class Lens {
 final CameraService app;
 final CameraManager manager;
 final SurfaceTextureHelper texture;
 final CapturerObserver observer;
 CameraCharacteristics info;
 CameraDevice device;
 CameraCaptureSession session;
 Surface surface;
 int generation,recoveries;
 void recover(int seq){
   if(seq!=generation)return;
   if(++recoveries>3){app.fail("Android interrompeu a câmera. Verifique as restrições de bateria.");return;}
   String name=id;
   close();
   int expected=generation;
   Main.report("Câmera interrompida. Tentando reabrir…");
   app.h.postDelayed(()->{
     if(expected==generation&&!app.ending)try{open(name);}catch(Exception ex){recover(generation);}
   },1200);
 }
 String id;
 int height=1080,fps=30;
 volatile int offset;
 int display;
 volatile long lastFrame;
 JSONObject values=new JSONObject(),options=new JSONObject();
 Lens(CameraService app,SurfaceTextureHelper texture,VideoSource source){
   this.app=app;this.texture=texture;observer=source.getCapturerObserver();
   manager=app.getSystemService(CameraManager.class);
 }
 void start(boolean front)throws Exception{
   for(String name:manager.getCameraIdList()){
     int facing=manager.getCameraCharacteristics(name).get(CameraCharacteristics.LENS_FACING);
     if(facing==(front?0:1)){open(name);return;}
   }
   throw new Exception("Lente indisponível");
 }
 void open(String name)throws Exception{
   close();
   int seq=generation;
   id=name;info=manager.getCameraCharacteristics(name);
   values=new JSONObject();options=new JSONObject();
   var map=info.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
   List<Size> sizes=Arrays.asList(map.getOutputSizes(SurfaceTexture.class));
   Size selected=sizes.stream().min(Comparator.comparingInt(s->Math.abs(s.getWidth()-height*16/9)+Math.abs(s.getHeight()-height))).get();
   height=selected.getHeight();
   texture.setTextureSize(selected.getWidth(),height);
   texture.getSurfaceTexture().setDefaultBufferSize(selected.getWidth(),height);
   surface=new Surface(texture.getSurfaceTexture());
   JSONArray profiles=new JSONArray();
   for(Size size:sizes)if(size.getWidth()==1280&&size.getHeight()==720||size.getWidth()==1920&&size.getHeight()==1080){
     profiles.put(size.getHeight()+"p30");
     long duration=map.getOutputMinFrameDuration(SurfaceTexture.class,size);
     if(size.getHeight()==1080&&duration>0&&duration<=16666667&&Arrays.stream(info.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES)).anyMatch(r->r.getUpper()==60))profiles.put("1080p60");
   }
   options.put("profile",profiles).put("rotation",new JSONArray("[0,90,180,270]"));
   JSONArray lenses=new JSONArray();
   for(String camera:manager.getCameraIdList()){
     Integer facing=manager.getCameraCharacteristics(camera).get(CameraCharacteristics.LENS_FACING);
     if(facing!=null&&(facing==0||facing==1))lenses.put((facing==0?"Frontal ":"Traseira ")+camera);
   }
   options.put("lens",lenses);
   for(int i=0;i<lenses.length();i++)if(lenses.getString(i).endsWith(" "+id))values.put("lens",lenses.getString(i));
   values.put("profile",height+"p"+fps);
   values.put("capture",selected.getWidth()+" × "+height);
   values.put("rotation",offset);
   Float zoom=info.get(CameraCharacteristics.SCALER_AVAILABLE_MAX_DIGITAL_ZOOM);
   if(zoom!=null&&zoom>1)range("zoom",1,zoom,0.1,1);
   Range<Integer> ev=info.get(CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE);
   if(ev!=null&&ev.getUpper()>ev.getLower())range("ev",ev.getLower(),ev.getUpper(),1,0);
   Float focus=info.get(CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE);
   if(focus!=null&&focus>0)range("focus",-1,focus,.1,-1);
   int[] modes=info.get(CameraCharacteristics.CONTROL_AWB_AVAILABLE_MODES);
   JSONArray wb=new JSONArray();
   for(int mode:modes)if(mode>0)wb.put(mode);
   if(wb.length()>1){options.put("wb",wb);values.put("wb",1);}
   if(Arrays.stream(info.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES)).anyMatch(n->n==1)){
     Range<Integer> iso=info.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE);
     Range<Long> time=info.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE);
     if(iso!=null&&time!=null){
       range("iso",0,Math.min(iso.getUpper(),6400),1,0);
       range("ms",Math.max(.1,time.getLower()/1e6),Math.min(1000./fps,time.getUpper()/1e6),.1,8);
     }
   }
   manager.openCamera(id,new CameraDevice.StateCallback(){
     public void onOpened(CameraDevice d){
       if(seq!=generation){d.close();return;}
       device=d;
       try{
         d.createCaptureSession(Collections.singletonList(surface),new CameraCaptureSession.StateCallback(){
           public void onConfigured(CameraCaptureSession s){
             if(seq!=generation){s.close();return;}
             session=s;
             try{
               apply();
               observer.onCapturerStarted(true);
               final int sensor=info.get(CameraCharacteristics.SENSOR_ORIENTATION);
               final boolean front=info.get(CameraCharacteristics.LENS_FACING)==0;
               var screen=app.getSystemService(WindowManager.class).getDefaultDisplay();
               var power=app.getSystemService(android.os.PowerManager.class);
               lastFrame=android.os.SystemClock.elapsedRealtime();
               texture.startListening(frame->{
                 lastFrame=android.os.SystemClock.elapsedRealtime();
                 if(power.isInteractive())display=screen.getRotation()*90;
                 SensorFrame.deliver(frame,observer,front,sensor,display,offset);
               });
             }catch(Exception e){app.fail("Configuração de câmera incompatível.");}
           }
           public void onConfigureFailed(CameraCaptureSession s){if(seq==generation)app.fail("Perfil indisponível.");}
         },app.h);
       }catch(Exception e){app.fail("Erro ao abrir a câmera.");}
     }
     public void onDisconnected(CameraDevice d){d.close();recover(seq);}
     public void onError(CameraDevice d,int error){d.close();if(error==ERROR_CAMERA_DISABLED){if(seq==generation)app.fail("Câmera bloqueada pelo Android.");}else recover(seq);}
   },app.h);
 }
 void range(String key,double min,double max,double step,double value)throws JSONException{
   options.put(key,new JSONObject().put("min",min).put("max",max).put("step",step));values.put(key,value);
 }
 void change(String key,String v)throws Exception{
   if(session==null||!options.has(key))return;
   if(options.optJSONArray(key)!=null){
     JSONArray list=options.getJSONArray(key);boolean valid=false;
     for(int i=0;i<list.length();i++)if(list.getString(i).equals(v))valid=true;
     if(!valid)return;
     if(key.equals("lens")){open(v.substring(v.indexOf(' ')+1));return;}
     if(key.equals("profile")){String[] p=v.split("p");height=Integer.parseInt(p[0]);fps=Integer.parseInt(p[1]);open(id);return;}
     values.put(key,Integer.parseInt(v));
   }else{
     JSONObject r=options.getJSONObject(key);
     double x=Double.parseDouble(v);
     if(!Double.isFinite(x)||x<r.getDouble("min")||x>r.getDouble("max"))return;
     values.put(key,x);
   }
   apply();
 }
 void apply()throws Exception{
   CaptureRequest.Builder b=device.createCaptureRequest(CameraDevice.TEMPLATE_RECORD);
   b.addTarget(surface);
   var ranges=info.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES);
   Range<Integer> rate=Arrays.stream(ranges).min(Comparator.comparingInt(r->Math.abs(fps-r.getUpper())*100+Math.abs(fps-r.getLower()))).get();
   b.set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE,rate);
   Rect a=info.get(CameraCharacteristics.SENSOR_INFO_ACTIVE_ARRAY_SIZE);
   double zoom=values.optDouble("zoom",1);
   int x=(int)(a.width()*(1-1/zoom)/2),y=(int)(a.height()*(1-1/zoom)/2);
   b.set(CaptureRequest.SCALER_CROP_REGION,new Rect(a.left+x,a.top+y,a.right-x,a.bottom-y));
   if(values.has("ev"))b.set(CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION,values.getInt("ev"));
   if(values.has("wb"))b.set(CaptureRequest.CONTROL_AWB_MODE,values.getInt("wb"));
   if(values.optInt("iso")>0){
     b.set(CaptureRequest.CONTROL_AE_MODE,0);
     b.set(CaptureRequest.SENSOR_SENSITIVITY,info.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE).clamp(values.getInt("iso")));
     b.set(CaptureRequest.SENSOR_EXPOSURE_TIME,info.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE).clamp((long)(values.getDouble("ms")*1e6)));
   }
   if(values.optDouble("focus",-1)>=0){
     b.set(CaptureRequest.CONTROL_AF_MODE,0);
     b.set(CaptureRequest.LENS_FOCUS_DISTANCE,(float)values.getDouble("focus"));
   }
   offset=values.getInt("rotation");
   int[] af=info.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES);
   if(values.optDouble("focus",-1)<0&&af!=null&&Arrays.stream(af).anyMatch(n->n==CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO))
     b.set(CaptureRequest.CONTROL_AF_MODE,CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO);
   session.setRepeatingRequest(b.build(),null,app.h);
   app.send("type","controls","mode","manual","options",options.toString(),"values",values.toString());
 }
 void close(){
   generation++;lastFrame=0;
   if(session!=null){session.close();texture.stopListening();observer.onCapturerStopped();session=null;}
   if(device!=null){device.close();device=null;}
   if(surface!=null){surface.release();surface=null;}
 }
}

