#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use image::{ImageFormat, ImageReader};
use minifb::{Key, KeyRepeat, ScaleMode, Window, WindowOptions};
use std::{io::{self, Cursor}, net::TcpStream, sync::{Arc, Mutex}, time::Duration};
use tungstenite::{client::IntoClientRequest, protocol::WebSocketConfig, Message};

const ORIGIN: &str = "http://127.0.0.1:8272";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Frame { w: usize, h: usize, pixels: Vec<u32>, matte: bool }
enum State { Empty, Clear, Live(Frame), Disconnected }

fn token(input: &str) -> Result<&str> {
    let t = input.trim().strip_prefix("http://127.0.0.1:8272/#").ok_or("URL")?;
    if t.len()!=43 || !t.bytes().all(|b| b.is_ascii_alphanumeric() || b==b'-' || b==b'_') {
        return Err("token".into());
    }
    Ok(t)
}

fn decode(packet: &[u8]) -> Result<Frame> {
    let header = packet.get(..4).ok_or("header")?;
    let n = u32::from_le_bytes(header.try_into()?) as usize;
    let payload = &packet[4..];
    let (jpg,mask) = if n==0 { (payload,None) } else {
        if n>=payload.len() { return Err("length".into()); }
        let (jpg,png)=payload.split_at(n);
        let r=ImageReader::with_format(Cursor::new(png),ImageFormat::Png);
        if r.into_dimensions()? != (256,256) {return Err("mask".into());}
        (jpg,Some(image::load_from_memory_with_format(png,ImageFormat::Png)?.into_luma8()))
    };
    let (w,h)=ImageReader::with_format(Cursor::new(jpg),ImageFormat::Jpeg).into_dimensions()?;
    if w==0 || h==0 || w>1920 || h>1920 || w*h>1920*1080 { return Err("size".into()); }
    let (w,h)=(w as usize,h as usize);
    let rgb=image::load_from_memory_with_format(jpg,ImageFormat::Jpeg)?.into_rgb8();
    let mut pixels=Vec::with_capacity(w*h);
    for (i,c) in rgb.as_raw().chunks_exact(3).enumerate() {
        let mut px=u32::from_be_bytes([0,c[0],c[1],c[2]]);
        if let Some(a)=&mask {
            let (x,y)=(i%w,i/w);
            let v=a.as_raw()[(y*256/h)*256+x*256/w] as u32;
            let bg=if (x/24+y/24)%2==0 {28} else {40};
            let blend=|b:u8| (b as u32*v+bg*(255-v))/255;
            px=(blend(c[0])<<16)|(blend(c[1])<<8)|blend(c[2]);
        }
        pixels.push(px);
    }
    Ok(Frame{w,h,pixels,matte:mask.is_some()})
}

type Slot=Arc<Mutex<State>>;
fn receive(url:String,slot:Slot)->Result<()> {
    let secret=token(&url)?;
    let stream=TcpStream::connect_timeout(&"127.0.0.1:8272".parse()?,Duration::from_secs(2))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut req="ws://127.0.0.1:8272/stream".into_client_request()?;
    req.headers_mut().insert("Origin",ORIGIN.parse()?);
    let config=WebSocketConfig{max_message_size:Some(12<<20),max_frame_size:Some(12<<20),..Default::default()};
    let (mut ws,_)=tungstenite::client::client_with_config(req,stream,Some(config))?;
    ws.send(Message::Text(secret.to_owned()))?;
    ws.send(Message::Text("next".into()))?;

    loop {
        match ws.read()? {
            Message::Binary(data) if data.starts_with(b"AUD0")=>continue,
            Message::Binary(data)=>{
                let f=decode(&data)?;
                *slot.lock().unwrap()=State::Live(f);
            }
            Message::Text(s) if s=="clear"=>{*slot.lock().unwrap()=State::Clear; continue;}
            Message::Text(s) if s=="wait"=>std::thread::sleep(Duration::from_millis(40)),
            Message::Ping(_)=>{ws.flush()?;continue;}
            Message::Pong(_)=>continue,
            _=>return Err("closed".into())
        }
        ws.send(Message::Text("next".into()))?;
    }
}
fn run()->Result<()> {
    let slot=Arc::new(Mutex::new(State::Empty));
    let check=std::env::args().any(|x|x=="--check");
    let mut count=[0;2];
    let mut test_url=None;
    if check {
        let mut s=String::new();
        io::stdin().read_line(&mut s)?;
        test_url=Some(s);
    }
    let title="LAN Webcam Rust | Copie a URL do OBS e pressione V";
    let mut win=Window::new(title,960,540,WindowOptions{resize:true,scale_mode:ScaleMode::AspectRatioStretch,..Default::default()})?;
    win.set_target_fps(60);
    let mut active=false;
    let mut shown=None;
    let blank=vec![0x10151c;960*540];
    let mut size=win.get_size();
    let mut dirty=true;
    while win.is_open() && !win.is_key_down(Key::Escape) {
        if !active && (test_url.is_some() || win.is_key_pressed(Key::V,KeyRepeat::No)) {
            let url=test_url.take().unwrap_or_else(||arboard::Clipboard::new().and_then(|mut c|c.get_text()).unwrap_or_default());
            if token(&url).is_ok() {
                active=true;
                win.set_title("LAN Webcam Rust | Saída local");
                let shared=slot.clone();
                std::thread::spawn(move||{
                    let _=receive(url,shared.clone());
                    *shared.lock().unwrap()=State::Disconnected;
                });
            } else {if check{return Err("url".into());}win.set_title("URL inválida | Copie a URL do OBS e pressione V");}
        }
        let mut state=slot.lock().unwrap();
        match &*state {
            State::Live(_)=>{if let State::Live(f)=std::mem::replace(&mut *state,State::Empty){dirty=true;shown=Some(f);}},
            State::Disconnected=>{if check{return Err("stream ended".into());}dirty=true;active=false;shown=None;win.set_title(title);*state=State::Empty;}
            State::Clear=>{dirty=true;shown=None;*state=State::Empty;}
            State::Empty=>{}
        }
        drop(state);
        if dirty || win.get_size()!=size {
            size=win.get_size();
            if let Some(f)=&shown {
                win.update_with_buffer(&f.pixels,f.w,f.h)?;
                if check && dirty {
                    if (f.w,f.h)!=(1920,1080) {return Err("resolution".into());}
                    count[f.matte as usize]+=1;
                    if count[f.matte as usize]==1 || count[f.matte as usize]==15 {println!("SHOWN {:?}",count);}
                    if count[0]>=15 && count[1]>=15 {return Ok(());}
                }
            }else{win.update_with_buffer(&blank,960,540)?;}
            dirty=false;
        }else{win.update();}
    }
    if check{return Err("closed early".into());}
    Ok(())
}
fn main(){if run().is_err(){std::process::exit(1);}}

#[test]
fn rejects_foreign_url_and_bad_frames(){
    assert!(token("http://example.org/#test").is_err());
    assert!(decode(&[1,2,3]).is_err());
    assert!(decode(&[255,255,255,255,0]).is_err());
}
