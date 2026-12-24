package br.lanwebcam.studio;
import android.app.*;
import android.content.*;
import android.os.*;
import java.net.URI;
import java.util.*;
import org.json.JSONObject;
import org.java_websocket.client.WebSocketClient;
import org.java_websocket.handshake.ServerHandshake;
import org.webrtc.*;

public class CameraService extends Service {
  static boolean running;
  static CameraService active;
  void setManual(boolean enabled){
    if(session==null){manual=enabled;return;}
    try{session.mode(enabled);}
    catch(Exception e){fail("Não foi possível reabrir a câmera.");}
  }
  static boolean initialized;
  WebSocketClient ws;
  PowerManager.WakeLock lock;
  android.net.wifi.WifiManager.WifiLock wifi;
  void releaseLocks(){
    if(wifi!=null&&wifi.isHeld())wifi.release();
    if(lock!=null&&lock.isHeld())lock.release();
  }
  CameraSession session;
  String code,ip;
  volatile String fingerprint,identity;
  int retries=0,attempt=0;
  boolean ending;
  String savedIP;
  boolean resume;
  boolean front,microphone,manual;
  void telemetry(){
    Intent b=registerReceiver(null,new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
    if(b!=null)send("type","health","power",""+b.getIntExtra(BatteryManager.EXTRA_PLUGGED,0),"charge",""+b.getIntExtra(BatteryManager.EXTRA_STATUS,0),"percent",""+getSystemService(BatteryManager.class).getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY),"temp",""+b.getIntExtra(BatteryManager.EXTRA_TEMPERATURE,-999));
  }
  String end="Câmera desligada.";
  final Handler h=new Handler(Looper.getMainLooper());
  final Runnable heartbeat=new Runnable(){public void run(){
    if(ws!=null&&ws.isOpen()){send("type","ping");if(session!=null){
      telemetry();
      Lens lens=session.camera;
      if(lens!=null&&lens.lastFrame>0&&SystemClock.elapsedRealtime()-lens.lastFrame>7000)lens.recover(lens.generation);
    }h.postDelayed(this,12000);}
  }};
  public IBinder onBind(Intent i){return null;}
  public int onStartCommand(Intent i,int flags,int id){
    if("stop".equals(i.getAction())){stopSelf();return START_NOT_STICKY;}
    if(running)return START_NOT_STICKY;
    running=true;active=this;
    NotificationManager nm=getSystemService(NotificationManager.class);
    nm.createNotificationChannel(new NotificationChannel("cam","Transmissão",NotificationManager.IMPORTANCE_LOW));
    PendingIntent stop=PendingIntent.getService(this,1,new Intent(this,CameraService.class).setAction("stop"),PendingIntent.FLAG_IMMUTABLE);
    manual=i.getBooleanExtra("manual",false);
    microphone=i.getBooleanExtra("microphone",false);
    startForeground(1,new Notification.Builder(this,"cam").setSmallIcon(android.R.drawable.ic_menu_camera)
      .setContentTitle("LAN Webcam").setContentText(microphone?"Câmera e microfone ativos":"Sessão de câmera ativa").setOngoing(true)
      .addAction(new Notification.Action.Builder(null,"Parar",stop).build()).build(),android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA|(microphone?android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE:0));
    resume=i.getBooleanExtra("resume",false);ip=i.getStringExtra("ip");
    code=i.getStringExtra("code");front=i.getBooleanExtra("front",false);
    savedIP=ip;
    connect();
    return START_NOT_STICKY;
  }
  void connect(){
    int n=++attempt;
    if(!resume){open(ip,n);return;}
    Main.report("Procurando o PC autorizado…");
    new Thread(()->{
      String addr=Discovery.find(Trusted.prefs(this).getString("identity",""),ip);
      h.post(()->{if(n==attempt&&!ending)open(addr,n);});
    }).start();
  }
  void open(String address,int n){
    ip=address;
    String url="https://"+ip+":8273";
    Main.report("Conectando…");
    try{
      ws=new WebSocketClient(new URI(url.replace("https:","wss:")+"/socket"),Collections.singletonMap("Origin",url)){
        public void onOpen(ServerHandshake shake){h.post(()->{
          if(n!=attempt||ending)return;
          Main.report(resume?"Reconectando…":"No PC, escolha Aceitar e lembrar este celular.");sendAuth();heartbeat.run();
        });}
        public void onMessage(String text){h.post(()->{if(n==attempt&&!ending)handle(text);});}
        public void onError(Exception e){h.post(()->{
          if(this!=ws)return;
          if(!resume)fail("Erro ao conectar a "+ip+":8273 • "+e.getClass().getSimpleName());
          else lost(this);
        });}
        public void onClose(int status,String reason,boolean remote){h.post(()->{
          if(this!=ws)return;
          switch(reason){
            case "busy":fail("Já existe uma sessão. Desconecte no PC e tente novamente.");break;
            case "panel":fail("O painel do PC não está conectado. Reabra o receptor.");break;
            case "pin":fail("PIN inválido ou expirado. Gere um novo convite no PC.");break;
            case "trust":fail("Celular não reconhecido. Use IP e PIN novamente.");break;
            case "slow":fail("Muitas tentativas. Aguarde um minuto.");break;
            default:lost(this);
          }
        });}
      };
      ws.setSocketFactory(Main.tls(this));ws.connect();
      h.postDelayed(()->{if(n==attempt&&!ending&&session==null)lost(ws);},resume?15000:90000);
    }catch(Exception e){fail("Erro ao abrir conexão segura.");}
  }
  void lost(WebSocketClient client){
    if(ending||client!=ws||client==null)return;
    ws=null;attempt++;client.close();
    h.removeCallbacks(heartbeat);
    if(session!=null){session.close();session=null;}
    releaseLocks();
    if(!resume||++retries>6){fail("Conexão encerrada. Confira IP, PIN ou autorização.");return;}
    Main.report("Sinal perdido • tentativa "+retries+" de 6");
    h.postDelayed(()->{if(!ending)connect();},Math.min(10000,2000*retries));
  }
  void sendAuth(){
    try{
      if(resume)send("token",Trusted.load(this,savedIP,Trusted.prefs(this).getString("fp","")));
      else send("token",code,"remember","yes");
    }catch(Exception e){fail("Autorize novamente com PIN.");}
    finally{code=null;}
  }
  void send(String... data){
    if(ws==null||!ws.isOpen())return;
    try{
      JSONObject j=new JSONObject();
      for(int n=0;n<data.length;n+=2)j.put(data[n],data[n+1]);
      ws.send(j.toString());
    }catch(Exception e){fail("Falha de sinalização.");}
  }
  void handle(String text){
    try{
      JSONObject m=new JSONObject(text);
      switch(m.getString("type")){
        case "waiting":Main.report("PIN aceito. Aguarde a confirmação no PC.");break;
        case "terminate":fail("Sessão encerrada pelo PC.");break;
        case "ready":
          if(session!=null)return;
          if(!m.isNull("device")||resume){
            String device=resume?Trusted.load(this,savedIP,Trusted.prefs(this).getString("fp","")):m.getString("device");
            Trusted.save(this,ip,fingerprint,device);
            Trusted.prefs(this).edit().putString("identity",identity).apply();
            resume=true;savedIP=ip;
          }
          lock=getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK,"LANWebcam:Video");
          lock.acquire();
          var manager=getApplicationContext().getSystemService(android.net.wifi.WifiManager.class);
          if(manager!=null){
            wifi=manager.createWifiLock(android.net.wifi.WifiManager.WIFI_MODE_FULL_HIGH_PERF,"LANWebcam:wifi");
            wifi.acquire();
          }
          if(!initialized){
            PeerConnectionFactory.initialize(PeerConnectionFactory.InitializationOptions.builder(this).createInitializationOptions());
            initialized=true;
          }
          session=new CameraSession(this);session.start(front);telemetry();break;
        case "adjust":
          if("manual".equals(m.optString("key"))){setManual("1".equals(m.optString("value")));break;}
          try{
            if(session.standard!=null)session.standard.change(m.getString("key"),m.getString("value"));
            else session.camera.change(m.getString("key"),m.getString("value"));
          }
          catch(Exception e){send("type","unsupported");}break;
        case "ice":session.ice(m.getString("candidate"));break;
        case "answer":session.answer(m.getString("sdp"));break;
        case "profile":session.rate(m.getInt("rate"));break;
      }
    }catch(Exception|LinkageError e){fail("Erro de câmera ou WebRTC • "+e.getClass().getSimpleName());}
  }
  void fail(String message){if(running&&!ending){ending=true;end=message;stopSelf();}}
  public void onDestroy(){
    running=false;active=null;ending=true;attempt++;
    if(ws!=null)ws.close();
    h.removeCallbacksAndMessages(null);
    try{if(session!=null)session.close();}
    finally{releaseLocks();Main.report(end);super.onDestroy();}
  }
}
