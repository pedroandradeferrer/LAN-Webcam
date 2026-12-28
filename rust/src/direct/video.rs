use std::{net::Ipv4Addr,sync::Arc,time::Duration};
use anyhow::{ensure,Result};
use openh264::{decoder::Decoder,formats::YUVSource};
use tokio::{sync::{mpsc,watch},time::{Instant,timeout}};
use webrtc::{
 api::{APIBuilder,media_engine::MediaEngine,setting_engine::SettingEngine,interceptor_registry::register_default_interceptors},
 ice::network_type::NetworkType,interceptor::registry::Registry,
 media::io::sample_builder::SampleBuilder,
 peer_connection::{RTCPeerConnection,configuration::RTCConfiguration},
 rtcp::payload_feedbacks::picture_loss_indication::PictureLossIndication,
 rtp::codecs::h264::H264Packet,
 rtp_transceiver::{RTCPFeedback,rtp_codec::{RTPCodecType,RTCRtpCodecCapability,RTCRtpCodecParameters}},
 track::track_remote::TrackRemote,
};

pub static COUNT:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
use std::sync::atomic::{AtomicU8,AtomicU64,Ordering::Relaxed};
static BACKEND:AtomicU8=AtomicU8::new(0);
pub static DECODED:AtomicU64=AtomicU64::new(0);
pub fn mode()->&'static str{
    match BACKEND.load(Relaxed){2=>"AMD AMF",1=>"MF · D3D11",3=>"OpenH264 · CPU",_=>"Iniciando"}
}

#[derive(Clone)]
pub struct Frame {pub mask:Option<Arc<Vec<u8>>>,pub w:usize,pub h:usize,pub pixels:Vec<u32>}
pub type Output=watch::Sender<Option<Arc<Frame>>>;

pub async fn peer(ip:Ipv4Addr)->Result<Arc<RTCPeerConnection>> {
    let mut config=SettingEngine::default();
    config.set_network_types(vec![NetworkType::Udp4]);
    config.set_include_loopback_candidate(ip.is_loopback());
    config.set_ip_filter(Box::new(move |addr|addr==ip));
    let mut media=MediaEngine::default();
    for (pt,profile) in [(102,"42e01f"),(104,"42001f")]{
        media.register_codec(RTCRtpCodecParameters{
            capability:RTCRtpCodecCapability{
                mime_type:"video/H264".into(),clock_rate:90000,
                sdp_fmtp_line:format!("level-asymmetry-allowed=1;packetization-mode=1;profile-level-id={profile}"),
                rtcp_feedback:vec![RTCPFeedback{typ:"nack".into(),parameter:"pli".into()}],
                ..Default::default()
            },payload_type:pt,..Default::default()
        },RTPCodecType::Video)?;
    }
    let registry=register_default_interceptors(Registry::new(),&mut media)?;
    let api=APIBuilder::new().with_media_engine(media).with_setting_engine(config).with_interceptor_registry(registry).build();
    Ok(Arc::new(api.new_peer_connection(RTCConfiguration::default()).await?))
}

// Recycle only frames the window has already released.
pub(super) fn publish(rgb:&[u8],w:usize,h:usize,out:&Output,spare:&mut Vec<u32>){
    let mut pixels=std::mem::take(spare);
    pixels.clear();
    pixels.extend(rgb.chunks_exact(3).map(|p|u32::from_be_bytes([0,p[0],p[1],p[2]])));
    submit(pixels,w,h,out,spare);
}

fn submit(mut pixels:Vec<u32>,w:usize,h:usize,out:&Output,spare:&mut Vec<u32>){
    repair_edges(&mut pixels,w,h);
    DECODED.fetch_add(1,Relaxed);
    COUNT.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
    let old=out.send_replace(Some(Arc::new(Frame{w,h,pixels,mask:None})));
    if let Some(frame)=old.and_then(Arc::into_inner){
        *spare=frame.pixels;
    }
}

fn decode(mut rx:mpsc::Receiver<bytes::Bytes>,out:Output,refresh:Arc<std::sync::atomic::AtomicBool>)->Result<()>{
    BACKEND.store(0,Relaxed);
    DECODED.store(0,Relaxed);
    let mut gpu:Option<super::gpu::Gpu>=None;
    let mut probe=true;
    let mut decoder=None;
    let mut rgb=Vec::new();
    let mut spare=Vec::new();
    while let Some(data)=rx.blocking_recv(){
        // Read actual visible dimensions from the first decodable IDR, including portrait.
        if probe {
            let mut initial=Decoder::new()?;
            let dimensions=match initial.decode(&data){
                Ok(Some(yuv))=>yuv.dimensions(),
                _=>{refresh.store(true,std::sync::atomic::Ordering::Release);continue}
            };
            let (w,h)=dimensions;
            ensure!(w>0 && h>0 && w<=1920 && h<=1920 && w*h<=1920*1088,"dimensions");
            drop(initial);
            probe=false;
            gpu=super::gpu::Gpu::new(w,h);
        }
        if let Some(hw)=gpu.as_mut(){
            match hw.decode(&data,&mut spare){
                Ok(Some((w,h)))=>{
                    BACKEND.store(if hw.amd{2}else{1},Relaxed);
                    let pixels=std::mem::take(&mut spare);
                    submit(pixels,w,h,&out,&mut spare);
                    #[cfg(test)] println!("D3D11 texture decoded");
                    continue;
                }
                Ok(None)=>continue,
                Err(())=>{
                    BACKEND.store(0,Relaxed);
                    gpu=None;
                    refresh.store(true,std::sync::atomic::Ordering::Release);
                    if !data.windows(4).any(|n|n[..3]==[0,0,1] && n[3]&31==5){continue;}
                }
            }
        }
        if decoder.is_none(){
            #[cfg(test)] println!("OpenH264 fallback");
            decoder=Some(Decoder::new()?);
        }
        match decoder.as_mut().unwrap().decode(&data){
            Ok(Some(yuv))=>{
                let (w,h)=yuv.dimensions();
                ensure!(w>0 && h>0 && w<=1920 && h<=1920 && w*h<=1920*1088,"dimensions");
                BACKEND.store(3,Relaxed);
                rgb.resize(w*h*3,0);
                yuv.write_rgb8(&mut rgb);
                publish(&rgb,w,h,&out,&mut spare);
            }
            Ok(None)=>(),
            Err(_)=>refresh.store(true,std::sync::atomic::Ordering::Release),
        }
    }
    Ok(())
}

async fn ingest(track:Arc<TrackRemote>,pc:std::sync::Weak<RTCPeerConnection>,out:Output)->Result<()>{
    ensure!(track.codec().capability.mime_type.eq_ignore_ascii_case("video/h264"));
    let (tx,rx)=mpsc::channel(2);
    let refresh=Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag=refresh.clone();
    let worker=tokio::task::spawn_blocking(move||decode(rx,out,flag));
    let mut samples=SampleBuilder::new(64,H264Packet::default(),90000);
    let mut waiting=true;
    let mut last=Instant::now()-Duration::from_secs(2);
    let mut timestamp=None;
    let mut bytes=0;
    loop {
        let (packet,_)=timeout(Duration::from_secs(12),track.read_rtp()).await??;
        if timestamp!=Some(packet.header.timestamp){timestamp=Some(packet.header.timestamp);bytes=0;}
        bytes+=packet.payload.len();
        ensure!(bytes<=4*1024*1024 && !worker.is_finished(),"decoder");
        samples.push(packet);
        while let Some(sample)=samples.pop(){
            if sample.prev_dropped_packets>0 || refresh.swap(false,std::sync::atomic::Ordering::AcqRel){waiting=true;}
            let idr=sample.data.windows(4).any(|n| n[..3]==[0,0,1] && n[3]&31==5);
            if waiting && !idr {continue;}
            waiting=tx.try_send(sample.data).is_err();
        }
        if waiting && last.elapsed()>=Duration::from_millis(500){
            let Some(conn)=pc.upgrade() else {break};
            conn.write_rtcp(&[Box::new(PictureLossIndication{sender_ssrc:0,media_ssrc:track.ssrc()})]).await?;
            last=Instant::now();
        }
    }
    Ok(())
}

pub fn attach(pc:&Arc<RTCPeerConnection>,out:Output,failed:mpsc::Sender<()>){
    let weak=Arc::downgrade(pc);
    pc.on_track(Box::new(move|track,_,_|{
        let (weak,out,failed)=(weak.clone(),out.clone(),failed.clone());
        Box::pin(async move {
            tokio::spawn(async move {
                let _=ingest(track,weak,out).await;
                let _=failed.try_send(());
            });
        })
    }));
}

// Some portrait streams contain narrow green columns at the coded edge.
// Replace only a continuous strip with a clear boundary, never a green scene.
pub(super) fn repair_edges(pixels:&mut [u32],w:usize,h:usize){
    if w<128 || h<128{return}
    for right in [false,true]{
        let column=|x:usize|if right{w-1-x}else{x};
        let green=|x:usize|{
            (0..64).filter(|&i|{
                let p=pixels[(i*(h-1)/63)*w+column(x)];
                let [_,r,g,b]=p.to_be_bytes();
                g>=95 && r<=36 && b<=36
            }).count()
        };
        let mut n=0;
        while n<8 && green(n)>=62{n+=1;}
        if n==0 || green(n)>6{continue}
        for row in pixels.chunks_exact_mut(w){
            let color=row[column(n)];
            for x in 0..n{row[column(x)]=color;}
        }
    }
}
