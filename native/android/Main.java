package br.lanwebcam.studio;
import android.app.*;
import android.content.*;
import android.os.*;
import android.view.*;
import android.widget.*;
import android.text.InputType;
import android.Manifest;
import java.net.*;
import java.util.concurrent.*;
import javax.net.ssl.*;
import java.security.cert.*;
import java.security.MessageDigest;

public class Main extends Activity {
  static Main visible;
  static String state="Informe o IPv4 exibido no PC e o PIN de seis dígitos.";
  TextView status;
  EditText host,pin;
  CheckBox front,mic,manual;
  Button start,last,forget,stop;
  int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
  void tile(View v,int color,int radius){
    var bg=new android.graphics.drawable.GradientDrawable();
    bg.setColor(color);bg.setCornerRadius(dp(radius));v.setBackground(bg);
  }
  void put(LinearLayout l,View v,int gap){
    var p=new LinearLayout.LayoutParams(-1,-2);p.topMargin=dp(gap);l.addView(v,p);
  }
  LinearLayout card(LinearLayout root,String text){
    var box=new LinearLayout(this);box.setOrientation(LinearLayout.VERTICAL);
    tile(box,0xff161e2a,20);box.setPadding(dp(18),dp(16),dp(18),dp(18));put(root,box,16);
    TextView label=new TextView(this);label.setText(text);label.setLetterSpacing(.1f);
    label.setTextSize(12);label.setTextColor(0xff81eed7);put(box,label,0);
    return box;
  }
  boolean launch;
  CheckBox auto;
  static final Handler ui=new Handler(Looper.getMainLooper());
  static void report(String text){ui.post(()->{state=text;if(visible!=null)visible.refresh();});}
  void refresh(){if(state.startsWith("PIN aceito"))pin.setText("");status.setText(state);start.setEnabled(!CameraService.running);
    if(CameraService.active!=null)manual.setChecked(CameraService.active.manual);
    stop.setVisibility(CameraService.running?View.VISIBLE:View.GONE);
    boolean saved=Trusted.prefs(this).contains("data");
    last.setVisibility(saved?View.VISIBLE:View.GONE);
    auto.setVisibility(saved?View.VISIBLE:View.GONE);
    forget.setVisibility(saved?View.VISIBLE:View.GONE);
    last.setEnabled(saved&&!CameraService.running);
    forget.setEnabled(saved&&!CameraService.running);
    last.setText(saved?"Conectar ao último PC • "+Trusted.prefs(this).getString("ip",""):"Nenhum PC autorizado");
    }
  protected void onResume(){super.onResume();visible=this;refresh();
    if(launch){
      launch=false;
      if(auto.isChecked()&&last.isEnabled()&&!getSystemService(KeyguardManager.class).isDeviceLocked())last.post(()->{if(visible==this&&last.isEnabled())last.performClick();});
    }}
  protected void onPause(){visible=null;super.onPause();}
  public void onCreate(Bundle b){
    super.onCreate(b);
    launch=b==null;
    last=new Button(this);
    forget=new Button(this);forget.setText("Esquecer PC neste telefone");
    auto=new CheckBox(this);auto.setText("Abrir o app e transmitir automaticamente");
    auto.setChecked(Trusted.prefs(this).getBoolean("auto",false));
    auto.setOnCheckedChangeListener((v,checked)->Trusted.prefs(this).edit().putBoolean("auto",checked).apply());
    forget.setOnClickListener(v->{Trusted.prefs(this).edit().clear().apply();auto.setChecked(false);host.setText("");getPreferences(0).edit().clear().apply();refresh();});
    ScrollView scroll=new ScrollView(this);
    LinearLayout col=new LinearLayout(this);
    col.setOrientation(LinearLayout.VERTICAL);
    int pad=(int)(24*getResources().getDisplayMetrics().density);
    col.setPadding(pad,pad*3,pad,pad);
    col.setBackgroundColor(0xff101723);
    TextView title=new TextView(this);title.setText("LAN Webcam 0.4.0");title.setTextSize(30);title.setTextColor(0xff67dfc3);
    host=new EditText(this);host.setHint("IP do PC • 192.168.1.10");host.setText(getPreferences(0).getString("ip",""));
    host.setSingleLine();
    pin=new EditText(this);pin.setHint("PIN");pin.setInputType(InputType.TYPE_CLASS_NUMBER|InputType.TYPE_NUMBER_VARIATION_PASSWORD);
    manual=new CheckBox(this);manual.setText("Configuração manual da câmera");
    TextView modeHint=new TextView(this);
    modeHint.setTextColor(0xff67dfc3);
    modeHint.setText("Automático • a câmera ajusta a imagem");
    manual.setOnCheckedChangeListener((button,enabled)->modeHint.setText(enabled?
        "Manual • ajuste os controles disponíveis no PC":"Automático • a câmera ajusta a imagem"));
    manual.setOnClickListener(v->{
      if(CameraService.active!=null){
        CameraService.active.setManual(manual.isChecked());
        manual.setChecked(CameraService.active.manual);
      }
    });
    mic=new CheckBox(this);mic.setText("Transmitir microfone para o OBS");
    front=new CheckBox(this);front.setChecked(getPreferences(0).getBoolean("front",false));front.setText("Usar câmera frontal");
    start=new Button(this);start.setText("Conectar e transmitir");
    stop=new Button(this);stop.setText("Parar câmera");
    status=new TextView(this);status.setTextSize(17);status.setPadding(0,pad,0,pad);
    TextView help=new TextView(this);help.setText("Controle a câmera pelo painel do PC\nApós conectar, pode bloquear a tela. Pare pela notificação ou aqui. Fechar o app nos recentes encerra a câmera.");
    getWindow().setStatusBarColor(0xff0b1018);
    getWindow().setNavigationBarColor(0xff0b1018);
    col.setPadding(dp(20),dp(44),dp(20),dp(50));col.setBackgroundColor(0xff0b1018);
    var header=new LinearLayout(this);header.setGravity(Gravity.CENTER_VERTICAL);
    ImageView mark=new ImageView(this);mark.setImageDrawable(getApplicationInfo().loadIcon(getPackageManager()));
    header.addView(mark,dp(54),dp(54));title.setPadding(dp(12),0,0,0);
    title.setTextSize(24);title.setTextColor(0xfff4f7ff);title.setText("LAN Webcam");
    title.setTypeface(android.graphics.Typeface.DEFAULT_BOLD);header.addView(title);put(col,header,0);
    for(Button btn:new Button[]{start,stop,last,forget}){
      tile(btn,btn==start?0xff60e5c4:btn==stop?0xff502532:0xff253449,14);
      btn.setAllCaps(false);btn.setMinHeight(dp(50));btn.setTextSize(16);
      btn.setTextColor(btn==start?0xff062420:btn==stop?0xffffcad4:0xffebf4ff);
    }
    for(EditText field:new EditText[]{host,pin}){
      tile(field,0xff0b111a,12);field.setPadding(dp(14),dp(13),dp(14),dp(13));
      field.setTextSize(18);field.setTextColor(0xffeff8ff);field.setHintTextColor(0xff96a7bf);
    }
    host.setHint("Endereço IP do computador");pin.setHint("PIN de 6 dígitos");
    pin.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(6)});
    status.setPadding(0,0,0,0);status.setTextSize(15);status.setTextColor(0xffccd7e8);
    var pairing=card(col,"CONEXÃO LOCAL");put(pairing,status,10);put(pairing,stop,10);put(pairing,last,10);
    put(pairing,host,14);put(pairing,pin,8);put(pairing,start,12);
    var capture=card(col,"VÍDEO E ÁUDIO");
    for(CheckBox cb:new CheckBox[]{front,mic,manual,auto}){
      cb.setButtonTintList(android.content.res.ColorStateList.valueOf(0xff60e5c4));
      cb.setTextColor(0xffe0e9f7);cb.setMinHeight(dp(46));cb.setTextSize(16);put(capture,cb,4);
    }
    modeHint.setTextSize(13);put(capture,modeHint,6);put(col,forget,10);
    help.setTextColor(0xff97acc4);help.append("\n\nLAN Webcam   •   0.4.0");put(col,help,16);
    scroll.addView(col);setContentView(scroll);
    stop.setOnClickListener(v->stopService(new Intent(this,CameraService.class)));
    last.setOnClickListener(v->connect(true));
    start.setOnClickListener(v->connect(false));
  }
  boolean pendingResume;
  @Override public void onRequestPermissionsResult(int request,String[] permissions,int[] results){
    super.onRequestPermissionsResult(request,permissions,results);
    if(request!=1&&request!=2)return;
    if(results.length==0||results[0]!=0){
      report(request==1?"Permita a câmera nas configurações do Android.":"Permita o áudio ou desmarque o microfone.");return;
    }
    start.post(()->connect(pendingResume));
  }
  void connect(boolean resume){
      pendingResume=resume;
      getSystemService(android.view.inputmethod.InputMethodManager.class).hideSoftInputFromWindow(pin.getWindowToken(),0);
      status.post(()->status.requestRectangleOnScreen(new android.graphics.Rect(0,0,status.getWidth(),status.getHeight())));
      if(CameraService.running){report("Já existe uma tentativa. Toque em Parar câmera para cancelar.");return;}
      if(checkSelfPermission(Manifest.permission.CAMERA)!=0){
        requestPermissions(Build.VERSION.SDK_INT>=33?new String[]{Manifest.permission.CAMERA,Manifest.permission.POST_NOTIFICATIONS}:new String[]{Manifest.permission.CAMERA},1);
        report("Aguardando permissão da câmera…");return;
      }
      if(mic.isChecked()&&checkSelfPermission(Manifest.permission.RECORD_AUDIO)!=0){
        requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO},2);
        report("Aguardando permissão do áudio…");return;
      }
      String ip=resume?Trusted.prefs(this).getString("ip",""):host.getText().toString().trim().replaceFirst("(?i)^https://","").replaceFirst("(:8273)?/?$",""),code=pin.getText().toString().trim();
      try{
        if(!ip.matches("[0-9]{1,3}([.][0-9]{1,3}){3}")||!InetAddress.getByName(ip).isSiteLocalAddress()||!resume&&!code.matches("[0-9]{6}"))throw new Exception();
      }catch(Exception e){report("Confira o IP privado sem porta e os seis dígitos.");return;}
      getPreferences(0).edit().putString("ip",ip).putBoolean("front",front.isChecked()).apply();
      state="Conectando a "+ip+"…";status.setText(state);start.setEnabled(false);last.setEnabled(false);
      startForegroundService(new Intent(this,CameraService.class).putExtra("ip",ip).putExtra("manual",manual.isChecked()).putExtra("microphone",mic.isChecked()).putExtra("resume",resume).putExtra("code",code).putExtra("front",front.isChecked()));
  }
  static SSLSocketFactory tls(CameraService service) throws Exception{
    SSLContext ctx=SSLContext.getInstance("TLS");
    ctx.init(null,new TrustManager[]{new X509TrustManager(){
      public X509Certificate[] getAcceptedIssuers(){return new X509Certificate[0];}
      public void checkClientTrusted(X509Certificate[] c,String a)throws CertificateException{throw new CertificateException();}
      public void checkServerTrusted(X509Certificate[] cert,String auth)throws CertificateException{
        try{
          cert[0].checkValidity();
          StringBuilder fp=new StringBuilder();
          for(byte b:MessageDigest.getInstance("SHA-256").digest(cert[0].getEncoded()))fp.append(String.format("%02X",b&255));
          service.fingerprint=fp.toString();
          StringBuilder server=new StringBuilder();
          for(byte b:MessageDigest.getInstance("SHA-256").digest(cert[0].getPublicKey().getEncoded()))server.append(String.format("%02X",b&255));
          service.identity=server.toString();
          if(service.resume){
            String known=Trusted.prefs(service).getString("identity","");
            if(!known.isEmpty()){
              if(!known.equals(service.identity))throw new CertificateException();
              return;
            }
            if(!service.fingerprint.equals(Trusted.prefs(service).getString("fp","")))throw new CertificateException();
            return;
          }
          CompletableFuture<Boolean> result=new CompletableFuture<>();
          ui.post(()->{
            Main m=visible;
            if(m==null){result.complete(false);return;}
            new AlertDialog.Builder(m).setTitle("Confira o certificado no PC")
              .setMessage("Abra Certificado SHA-256 no receptor. Confirme somente se for idêntico.\n\n"+fp)
              .setPositiveButton("Confere",(d,i)->result.complete(true))
              .setNegativeButton("Cancelar",(d,i)->result.complete(false))
              .setOnCancelListener(d->result.complete(false)).show();
          });
          if(!result.get(60,TimeUnit.SECONDS))throw new CertificateException();
        }catch(Exception e){throw new CertificateException(e);}
      }
    }},null);
    return ctx.getSocketFactory();
  }
}
