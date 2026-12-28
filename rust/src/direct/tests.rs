use super::{server::*,video};
use anyhow::{Result,ensure};
use std::{net::{Ipv4Addr,SocketAddr},sync::Arc,time::Duration};
use tokio::{net::TcpStream,sync::mpsc,time::{sleep,timeout}};
use tokio_rustls::{rustls::{self,pki_types::ServerName},TlsConnector};
use tokio_tungstenite::{WebSocketStream,tungstenite::{client::IntoClientRequest,Message}};
use futures_util::{SinkExt,StreamExt};
use serde_json::{json,Value};
use webrtc::{peer_connection::{peer_connection_state::RTCPeerConnectionState,sdp::session_description::RTCSessionDescription},
    track::track_local::track_local_static_sample::TrackLocalStaticSample,rtp_transceiver::rtp_codec::RTCRtpCodecCapability};

#[test]
fn restrict_ice(){
    let ip=Ipv4Addr::LOCALHOST;
    let line="candidate:1 1 udp 123 127.0.0.1 5050 typ host";
    assert!(candidate(line,ip));
    assert!(!candidate(line,Ipv4Addr::UNSPECIFIED));
    assert!(!candidate(&line.replace("host","relay"),ip));
    assert!(!valid_offer(&format!("m=video 9 RTP/AVP 102\na=rtpmap:102 H264/90000\na={line}")));
}

type Ws=WebSocketStream<tokio_rustls::client::TlsStream<TcpStream>>;
async fn connect(addr:SocketAddr,tls:&TlsConnector,pin:&str)->Result<Ws>{
    let stream=tls.connect(ServerName::IpAddress(addr.ip().into()),TcpStream::connect(addr).await?).await?;
    let mut req=format!("wss://{addr}/socket").into_client_request()?;
    req.headers_mut().insert("Origin",format!("https://{addr}").parse()?);
    let (mut ws,_)=tokio_tungstenite::client_async(req,stream).await?;
    ws.send(Message::Text(json!({"token":pin,"remember":"yes"}).to_string())).await?;
    Ok(ws)
}
async fn next(ws:&mut Ws)->Result<Value>{
    let msg=ws.next().await.expect("socket closed")?;
    Ok(serde_json::from_str(msg.to_text()?)?)
}
fn encode(color:[u8;3])->Result<Vec<u8>>{
    use openh264::{encoder::Encoder,formats::{RgbSliceU8,YUVBuffer}};
    let data=color.repeat(320*240);
    let yuv=YUVBuffer::from_rgb_source(RgbSliceU8::new(&data,(320,240)));
    let mut encoder=Encoder::new()?;
    let bytes=encoder.encode(&yuv)?.to_vec();
    Ok(bytes)
}

#[tokio::test(flavor="multi_thread",worker_threads=2)]
async fn direct_video()->Result<()>{
    timeout(Duration::from_secs(45),session()).await?
}
async fn session()->Result<()>{
    let ip=Ipv4Addr::LOCALHOST;
    let (ui,mut events)=mpsc::unbounded_channel();
    let (stop,rx)=mpsc::channel(1);
    let server=Server::bind(ip,Ipv4Addr::new(255,0,0,0),0,ui,rx).await?;
    let addr=server.listener.local_addr()?;
    let mut roots=rustls::RootCertStore::empty();
    roots.add(server.der.clone())?;
    let tls=TlsConnector::from(Arc::new(rustls::ClientConfig::builder().with_root_certificates(roots).with_no_client_auth()));
    let task=tokio::spawn(server.run());
    let Some(Screen::Idle(pin,..))=events.recv().await else {panic!("start")};
    let mut bad=connect(addr,&tls,"000000").await?;
    assert!(matches!(bad.next().await,Some(Ok(Message::Close(_)))));
    let mut ws=connect(addr,&tls,&pin).await?;
    assert_eq!(next(&mut ws).await?["type"],"waiting");
    let Some(Screen::Confirm(peer,tx))=events.recv().await else {panic!("confirm")};
    assert_eq!(peer,ip);
    assert!(tx.send(Decision::Remember).is_ok());
    let ready=next(&mut ws).await?;
    let token=ready["device"].as_str().unwrap();
    assert_eq!(ready["type"],"ready");
    let Some(Screen::Video(mut frames,control,mut health,cmd))=events.recv().await else {panic!("video")};
    let sender=video::peer(ip).await?;
    let track=Arc::new(TrackLocalStaticSample::new(RTCRtpCodecCapability{
        mime_type:"video/H264".into(),clock_rate:90000,
        sdp_fmtp_line:"level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f".into(),
        ..Default::default()
    },"camera".into(),"lan".into()));
    sender.add_track(track.clone()).await?;
    let offer=sender.create_offer(None).await?;
    ws.send(Message::Text(json!({"type":"offer","sdp":offer.sdp}).to_string())).await?;
    let mut done=sender.gathering_complete_promise().await;
    sender.set_local_description(offer).await?;
    done.recv().await;
    let local=sender.local_description().await.unwrap();
    for line in local.sdp.lines().filter_map(|l|l.strip_prefix("a=candidate:")){
        ws.send(Message::Text(json!({"type":"ice","candidate":format!("candidate:{line}")}).to_string())).await?;
    }
    let answer=next(&mut ws).await?;
    assert_eq!(answer["type"],"answer");
    sender.set_remote_description(RTCSessionDescription::answer(answer["sdp"].as_str().unwrap().into())?).await?;
    assert_eq!(next(&mut ws).await?["type"],"profile");
    cmd.send(("manual".into(),"1".into())).await.unwrap();
    assert_eq!(next(&mut ws).await?["key"],"manual");
    control.send_replace(6000);
    assert_eq!(next(&mut ws).await?["rate"],6000);
    ws.send(Message::Text(json!({"type":"health","power":"1","charge":"2","percent":"65"}).to_string())).await?;
    health.changed().await?;
    assert_eq!(&*health.borrow(),"65% carregando");
    timeout(Duration::from_secs(12),async{
        while sender.connection_state()!=RTCPeerConnectionState::Connected{sleep(Duration::from_millis(30)).await;}
    }).await.expect("ICE / DTLS");
    for (color,shift) in [([255,0,0],16u32),([0,0,255],0)]{
        let data=encode(color)?;
        let mut ok=false;
        for _ in 0..60 {
            track.write_sample(&webrtc::media::Sample{data:data.clone().into(),duration:Duration::from_millis(33),..Default::default()}).await?;
            sleep(Duration::from_millis(40)).await;
            if let Some(f)=frames.borrow_and_update().clone(){
                ensure!((f.w,f.h)==(320,240));
                if (f.pixels[1000]>>shift)&255>180 {ok=true;break;}
            }
        }
        ensure!(ok,"missing decoded color channel {shift}");
    }
    stop.send(()).await?;
    assert_eq!(next(&mut ws).await?["type"],"terminate");
    assert!(matches!(events.recv().await,Some(Screen::Idle(..))));
    sender.close().await?;
    let mut saved=connect(addr,&tls,token).await?;
    assert_eq!(next(&mut saved).await?["type"],"ready");
    assert!(matches!(events.recv().await,Some(Screen::Video(..))));
    stop.send(()).await?;
    assert_eq!(next(&mut saved).await?["type"],"terminate");
    assert!(matches!(events.recv().await,Some(Screen::Idle(..))));
    drop(stop);
    task.await??;
    Ok(())
}

#[test]
fn full_hd_buffers(){
    let (w,h)=(1920,1080);
    let mut rgb:Vec<u8>=(0..w*h*3).map(|i|i as u8).collect();
    let (out,rx)=tokio::sync::watch::channel(None);
    let mut spare=Vec::new();
    video::publish(&rgb,w,h,&out,&mut spare);
    let held=rx.borrow().clone().unwrap();
    rgb[0]=255;
    video::publish(&rgb,w,h,&out,&mut spare);
    assert!(spare.is_empty());
    assert_eq!(held.pixels[0],0x000102);
    drop(held);
    let mut pointers=std::collections::HashSet::new();
    for i in 0..60 {
        rgb[1]=i;
        video::publish(&rgb,w,h,&out,&mut spare);
        let frame=rx.borrow().clone().unwrap();
        assert_eq!(frame.pixels[0],0xff0002 | (i as u32)<<8);
        assert_eq!(frame.pixels.len(),w*h);
        pointers.insert(frame.pixels.as_ptr());
        assert!(spare.capacity()>=w*h);
    }
    assert_eq!(pointers.len(),2);
    video::publish(&[4,5,6],1,1,&out,&mut spare);
    assert_eq!(rx.borrow().as_ref().unwrap().pixels,[0x040506]);
}

#[test]
fn phone_power(){
    assert_eq!(battery(&json!({"percent":"100","charge":"5","power":"1"})).unwrap(),"100% cheia");
    assert_eq!(battery(&json!({"percent":"70","charge":"4","power":"2"})).unwrap(),"70% na tomada");
    assert_eq!(battery(&json!({"percent":"53","charge":"3","power":"0"})).unwrap(),"53%");
    assert!(battery(&json!({"percent":"101","power":"1"})).is_none());
}

#[test]
fn full_hd_workload(){
    use std::{hint::black_box,time::Instant};
    let (w,h)=(1080usize,1920usize);
    let mut data=vec![128u8;w*h*3/2];
    for (i,p) in data[..w*h].iter_mut().enumerate(){*p=(16+i%219) as u8;}
    let mut f=video::Frame{w,h,pixels:vec![],mask:None};
    super::gpu::convert(&data,w,h,&mut f.pixels).unwrap();
    let ptr=f.pixels.as_ptr();
    let start=Instant::now();
    for _ in 0..12{
        super::gpu::convert(black_box(&data),w,h,&mut f.pixels).unwrap();
        assert_eq!(ptr,f.pixels.as_ptr());
        black_box(&f.pixels);
    }
    let fast=start.elapsed().as_secs_f64()*1000./12.;
    let mut rgb=vec![0u8;w*h*3];
    let mut old=Vec::with_capacity(w*h);
    let start=Instant::now();
    for _ in 0..12{
        let (y,uv)=black_box(&data).split_at(w*h);
        for (row,line) in rgb.chunks_exact_mut(w*3).enumerate(){
            let chroma=&uv[row/2*w..];
            for (x,p) in line.chunks_exact_mut(3).enumerate(){
                let l=298*(y[row*w+x] as i32-16)+128;
                let u=chroma[x&!1] as i32-128;
                let v=chroma[x|1] as i32-128;
                let byte=|n:i32|(n>>8).clamp(0,255) as u8;
                p.copy_from_slice(&[byte(l+409*v),byte(l-100*u-208*v),byte(l+516*u)]);
            }
        }
        old.clear();
        old.extend(rgb.chunks_exact(3).map(|p|u32::from_be_bytes([0,p[0],p[1],p[2]])));
        black_box(&old);
    }
    let slow=start.elapsed().as_secs_f64()*1000./12.;
    assert!(old.iter().zip(&f.pixels).all(|(a,b)|(*a as u8).abs_diff(*b as u8)<=2));
    println!("BENCH NV12 1080x1920 old_ms={slow:.3} new_ms={fast:.3} scratch_saved={} preview_bytes={}",rgb.len(),super::preview::texture(&f).pixels.len()*4);
}
