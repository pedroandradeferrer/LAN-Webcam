use super::video::{self,Frame};
use anyhow::{ensure,Result};
use futures_util::{SinkExt,StreamExt};
use tokio::{net::{TcpListener,TcpStream},sync::{mpsc,watch},time::{timeout,Duration,Instant}};
use tokio_rustls::{rustls::{self,pki_types::{PrivateKeyDer,PrivatePkcs8KeyDer}},TlsAcceptor};
use tokio_tungstenite::{accept_hdr_async_with_config,tungstenite::{Message,protocol::{WebSocketConfig,CloseFrame,frame::coding::CloseCode},handshake::server::{Request,Response}},WebSocketStream};
use std::{net::Ipv4Addr,sync::Arc};
use super::pair;
use sha2::{Digest,Sha256};
use serde_json::{json,Value};
use webrtc::{ice_transport::ice_candidate::RTCIceCandidateInit,peer_connection::{RTCPeerConnection,sdp::session_description::RTCSessionDescription}};

type Socket=WebSocketStream<tokio_rustls::server::TlsStream<TcpStream>>;
pub const PORT:u16=8273;
pub enum Manage{New,Fixed(bool),Forget}
pub enum Decision{Allow,Remember,Deny}
pub enum Screen {
    Idle(String,String,String,bool,bool), // pin, fingerprint, last status
    Confirm(Ipv4Addr,tokio::sync::oneshot::Sender<Decision>),
    Video(watch::Receiver<Option<Arc<Frame>>>,watch::Sender<u32>,watch::Receiver<String>,mpsc::Sender<(String,String)>),
    Controls(Value,Value,bool),
    Unsupported,
    Fatal,
}
pub const RATES:[u32;5]=[1500,3500,6000,10000,15000];
pub fn battery(m:&Value)->Option<String>{
    let percent=m["percent"].as_str()?.parse::<u8>().ok()?;
    if percent>100{return None}
    let state=match m["charge"].as_str(){
        Some("2")=>" carregando",Some("5")=>" cheia",
        _ if m["power"].as_str()?.parse::<u8>().ok()?>0=>" na tomada",
        _=>""
    };
    Some(format!("{percent}%{state}"))
}
pub struct Server {
    pub ip:Ipv4Addr,
    pub mask:Ipv4Addr,
    pub der:rustls::pki_types::CertificateDer<'static>,
    tls:TlsAcceptor,
    pub listener:TcpListener,
    pub ui:mpsc::UnboundedSender<Screen>,
    trust:pair::Trust,
    pub manage:mpsc::Receiver<Manage>,
    pub stop:mpsc::Receiver<()>,
}
pub fn candidate(line:&str,remote:Ipv4Addr)->bool {
    let f:Vec<_>=line.split_ascii_whitespace().collect();
    line.len()<1024 && !line.contains(['\r','\n']) && f.len()>=8 &&
    f[0].starts_with("candidate:") && f[1]=="1" && f[2].eq_ignore_ascii_case("udp") &&
    f[4].parse::<Ipv4Addr>()==Ok(remote) && f[5].parse::<u16>().is_ok_and(|p|p>0) &&
    f[6]=="typ" && f[7]=="host"
}
pub fn valid_offer(s:&str)->bool {
    let mut video=0;
    let mut audio=0;
    for l in s.lines(){
        if l.starts_with("a=candidate:"){return false;}
        if l.starts_with("m=video "){video+=1;}
        else if l.starts_with("m=audio "){audio+=1;}
        else if l.starts_with("m="){return false;}
    }
    video==1 && audio<=1 && s.to_ascii_lowercase().contains("h264/90000")
}

async fn send(ws:&mut Socket,msg:Value)->Result<()>{
    timeout(Duration::from_secs(3),ws.send(Message::Text(msg.to_string()))).await??;
    Ok(())
}
async fn read(ws:&mut Socket)->Result<Value>{
    loop {
        match ws.next().await.ok_or_else(||anyhow::anyhow!("closed"))?? {
            Message::Text(s)=>return Ok(serde_json::from_str(&s)?),
            Message::Ping(_)|Message::Pong(_)=>ws.flush().await?,
            _=>anyhow::bail!("closed")
        }
    }
}
impl Server {
    pub async fn bind(ip:Ipv4Addr,mask:Ipv4Addr,port:u16,ui:mpsc::UnboundedSender<Screen>,stop:mpsc::Receiver<()>)->Result<Self>{
        ensure!(ip.is_private() || cfg!(test) && ip.is_loopback());
        let _=rustls::crypto::ring::default_provider().install_default();
        let listener=TcpListener::bind((ip,port)).await?;
        let trust=pair::Trust::load(ip)?;
        let der=rustls::pki_types::CertificateDer::from(trust.cert.clone());
        let key=PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(trust.key.clone()));
        let config=rustls::ServerConfig::builder().with_no_client_auth().with_single_cert(vec![der.clone()],key)?;
        let manage=mpsc::channel(1).1;
        Ok(Self{ip,mask,der,manage,trust,tls:TlsAcceptor::from(Arc::new(config)),listener,ui,stop})
    }
    async fn accept(&self,tcp:TcpStream)->Result<Socket>{
        let tls=self.tls.accept(tcp).await?;
        let origin=format!("https://{}:{}",self.ip,self.listener.local_addr()?.port());
        let options=WebSocketConfig{max_message_size:Some(65536),max_frame_size:Some(65536),..Default::default()};
        Ok(accept_hdr_async_with_config(tls,move |req:&Request,res:Response|{
            if req.uri().path()=="/socket" && req.headers().get("origin").is_some_and(|v|v.as_bytes()==origin.as_bytes()){
                Ok(res)
            }else{Err(Response::builder().status(403).body(None).unwrap())}
        },Some(options)).await?)
    }
    pub async fn run(mut self)->Result<()>{
        let fingerprint=format!("{:X}",Sha256::digest(&self.der));
        let mut status=String::new();
        let mut fails=0;
        loop {
            let pin=self.trust.pin.clone().unwrap_or_else(pair::pin);
            let deadline=Instant::now()+Duration::from_secs(120);
            self.ui.send(Screen::Idle(pin.clone(),fingerprint.clone(),status.clone(),self.trust.pin.is_some(),self.trust.device.is_some())).map_err(|_|anyhow::anyhow!("ui"))?;

            loop {
                let (tcp,addr)=tokio::select!{
                    a=self.listener.accept()=>a?,
                    _=tokio::time::sleep_until(deadline),if self.trust.pin.is_none()=>break,
                    Some(cmd)=self.manage.recv()=>{
                        match cmd{
                            Manage::New=>if self.trust.pin.is_some(){self.trust.pin=Some(pair::pin())},
                            Manage::Fixed(enabled)=>self.trust.pin=enabled.then(||pin.clone()),
                            Manage::Forget=>self.trust.device=None
                        }
                        self.trust.save()?;
                        status.clear();
                        break
                    },
                    _=self.stop.recv()=>return Ok(()),
                };
                let std::net::IpAddr::V4(remote)=addr.ip() else {continue};
                if !(remote.is_private() || cfg!(test) && remote.is_loopback()) ||
                    (u32::from(remote)^u32::from(self.ip)) & u32::from(self.mask)!=0 {continue;}
                let Ok(Ok(mut ws))=timeout(Duration::from_secs(65),self.accept(tcp)).await else {continue};
                let Ok(Ok(hello))=timeout(Duration::from_secs(6),read(&mut ws)).await else {continue};
                let token=hello["token"].as_str().unwrap_or("");
                let known=self.trust.known(token);
                if !known && ((self.trust.pin.is_none() && Instant::now()>=deadline) || token!=pin){
                    fails+=1;
                    let reason=if fails>=5 {"slow"}else if token.len()==64{"trust"}else{"pin"};
                    let _=timeout(Duration::from_secs(1),ws.close(Some(CloseFrame{code:CloseCode::Policy,reason:reason.into()}))).await;
                    if fails>=5 {
                        status="Muitas tentativas. Novo PIN em 60 s.".into();
                        let _=self.ui.send(Screen::Idle("------".into(),fingerprint.clone(),status.clone(),self.trust.pin.is_some(),self.trust.device.is_some()));
                        tokio::time::sleep(Duration::from_secs(60)).await;
                        fails=0;status.clear();
                        break;
                    }
                    continue;
                }
                let mut device=None;
                if !known{
                if send(&mut ws,json!({"type":"waiting"})).await.is_err(){break;}
                let (tx,rx)=tokio::sync::oneshot::channel();
                let _=self.ui.send(Screen::Confirm(remote,tx));
                match timeout(Duration::from_secs(60),rx).await{
                    Ok(Ok(Decision::Allow))=>(),
                    Ok(Ok(Decision::Remember))=>device=Some(self.trust.remember()?),
                    _=>{
                    let _=send(&mut ws,json!({"type":"terminate"})).await;
                    status="Pedido encerrado.".into();
                    break;
                }
                }}
                fails=0;
                let pc=video::peer(self.ip).await?;
                let result=tokio::select!{
                    r=Self::stream(&self.ui,&mut ws,&pc,remote,device)=>r,
                    _=self.stop.recv()=>Ok(()),
                };
                let _=send(&mut ws,json!({"type":"terminate"})).await;
                timeout(Duration::from_secs(5),pc.close()).await??;
                status=if result.is_ok() {"Sessao encerrada."} else {"Sem video. Confira H.264, rede e PIN."}.into();
                break;
            }
        }
    }
    async fn stream(ui:&mpsc::UnboundedSender<Screen>,ws:&mut Socket,pc:&Arc<RTCPeerConnection>,remote:Ipv4Addr,device:Option<String>)->Result<()>{
        let (tx,rx)=watch::channel(None);
        let (fail,mut failed)=mpsc::channel(1);
        video::attach(pc,tx,fail);
        send(ws,json!({"type":"ready","device":device})).await?;
        let (control,mut rate)=watch::channel(3500u32);
        let (power,health)=watch::channel(String::new());
        let (commands,mut requests)=mpsc::channel::<(String,String)>(16);
        let _=ui.send(Screen::Video(rx.clone(),control,health,commands));
        let mut control_count=0;
        let mut control_time=Instant::now();
        let mut offered=false;
        let mut candidates=0;
        let mut last=Instant::now();
        let mut frames=rx;
        loop {
            tokio::select!{
                _=tokio::time::sleep_until(last+Duration::from_secs(25))=>anyhow::bail!("no frames"),
                _=failed.recv()=>anyhow::bail!("track ended"),
                res=frames.changed()=>{res?;last=Instant::now();},
                Ok(())=rate.changed(),if offered=>{
                    let target=*rate.borrow_and_update();
                    if RATES.contains(&target){send(ws,json!({"type":"profile","rate":target})).await?;}
                },
                Some((key,value))=requests.recv(),if offered=>{
                    send(ws,json!({"type":"adjust","key":key,"value":value})).await?;
                },
                msg=read(ws)=>{
                    let m=msg?;
                    match m["type"].as_str(){
                        Some("offer") if !offered=>{
                            let s=m["sdp"].as_str().unwrap_or_default();
                            ensure!(valid_offer(s));
                            timeout(Duration::from_secs(10),async {
                                pc.set_remote_description(RTCSessionDescription::offer(s.to_owned())?).await?;
                                let answer=pc.create_answer(None).await?;
                                let mut done=pc.gathering_complete_promise().await;
                                pc.set_local_description(answer).await?;
                                done.recv().await;
                                let desc=pc.local_description().await.ok_or_else(||anyhow::anyhow!("answer"))?;
                                ensure!(desc.sdp.contains("a=candidate:"));
                                send(ws,json!({"type":"answer","sdp":desc.sdp})).await?;
                                send(ws,json!({"type":"profile","rate":3500})).await
                            }).await??;
                            offered=true;
                        }
                        Some("ice") if offered=>{
                            candidates+=1;
                            ensure!(candidates<=64);
                            let line=m["candidate"].as_str().unwrap_or_default();
                            if candidate(line,remote){
                                pc.add_ice_candidate(RTCIceCandidateInit{candidate:line.into(),sdp_mid:Some("0".into()),sdp_mline_index:Some(0),..Default::default()}).await?;
                            }
                        }
                        Some("health")=>{if let Some(text)=battery(&m){power.send_replace(text);}},
                        Some("controls"|"unsupported")=>{
                            if control_time.elapsed()>=Duration::from_secs(1){control_count=0;control_time=Instant::now();}
                            control_count+=1;ensure!(control_count<=40);
                            if m["type"]=="unsupported"{let _=ui.send(Screen::Unsupported);continue}
                            let options:Value=serde_json::from_str(m["options"].as_str().unwrap_or(""))?;
                            let values:Value=serde_json::from_str(m["values"].as_str().unwrap_or(""))?;
                            ensure!(options.is_object()&&values.is_object());
                            let _=ui.send(Screen::Controls(options,values,m["mode"]=="manual"));
                        }
                        Some("ping")=>(),
                        _=>anyhow::bail!("invalid message")
                    }
                }
            }
        }
    }
}
