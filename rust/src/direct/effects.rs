use super::{video::Frame,fun::{Timeline,Mode}};
use std::{ffi::c_void,sync::{Arc,Mutex},time::{Instant,Duration}};
use tokio::sync::watch;

#[derive(Clone,Copy,Default,PartialEq)]
pub struct Settings{
    pub negative:bool,pub mono:bool,pub freeze:bool,pub pixel:bool,
    pub fps:u8, // half-frames per second, zero follows the source
    pub background:u8,pub mode:Mode,pub seconds:u8,
}
pub const SPEEDS:[(u8,&str);7]=[(0,"Original"),(1,"0,5 FPS"),(2,"1 FPS"),(4,"2 FPS"),(10,"5 FPS"),(20,"10 FPS"),(30,"15 FPS")];
const N:usize=256*256;
static MODEL:&[u8]=include_bytes!("../../selfie.onnx");
extern "C"{
    fn segment_open(data:*const u8,n:u32,gpu:i32)->*mut c_void;
    fn segment_run(p:*mut c_void,rgb:*const f32,alpha:*mut f32)->i32;
    fn segment_close(p:*mut c_void);
}
struct Model(*mut c_void,bool);
impl Drop for Model{fn drop(&mut self){unsafe{segment_close(self.0)}}}
impl Model{
    fn open(gpu:bool)->Option<Self>{
        let ptr=unsafe{segment_open(MODEL.as_ptr(),MODEL.len() as u32,gpu as i32)};
        if ptr.is_null(){None}else{Some(Self(ptr,gpu))}
    }
    fn predict(&self,input:&[f32])->Option<Vec<u8>>{
        if input.len()!=3*N{return None}
        let mut output=vec![0f32;N];
        if unsafe{segment_run(self.0,input.as_ptr(),output.as_mut_ptr())}==0 || output.iter().any(|p|!p.is_finite()){return None}
        Some(output.into_iter().map(|v|((v-0.28)*580.) as u8).collect())
    }
}
fn effective(mut s:Settings)->Settings{
    match s.mode{
        Mode::Dialup=>{s.pixel=true;s.fps=4;}
        Mode::Security=>{s.mono=true;s.fps=10;}
        Mode::Delay=>s.fps=20,
        Mode::Slides=>s.fps=30,
        _=>()
    }
    s
}
fn due(s:Settings,last:Option<Instant>,now:Instant)->bool{
    match last{None=>true,Some(t)=>!s.freeze&&(s.fps==0||now.duration_since(t).as_micros()>=2_000_000/s.fps as u128)}
}
fn filter(f:&mut Frame,s:Settings){
    if s.pixel{
        let step=(f.w/48).max(1);
        for i in 0..f.pixels.len(){
            f.pixels[i]=f.pixels[(i/f.w/step*step)*f.w+(i%f.w/step*step)];
        }
    }
    if s.mono||s.negative{
        for p in &mut f.pixels{
            if s.mono{let [_,r,g,b]=p.to_be_bytes();let y=(77*r as u32+150*g as u32+29*b as u32)>>8;*p=y*0x10101;}
            if s.negative{*p^=0xffffff;}
        }
    }
}
fn blur(f:&mut Frame,mask:&[u8]){
    use image::{ImageBuffer,Rgba,imageops::{resize,FilterType}};
    let src=ImageBuffer::<Rgba<u8>,_>::from_raw(f.w as u32,f.h as u32,bytemuck::cast_slice::<u32,u8>(&f.pixels)).unwrap();
    let small=resize(&src,48,48,FilterType::Nearest);
    let soft=image::imageops::blur(&small,2.0);
    for (y,row) in f.pixels.chunks_exact_mut(f.w).enumerate(){
        for (x,p) in row.iter_mut().enumerate(){
            let a=mask[(y*256/f.h)*256+x*256/f.w] as u32;
            let [b,g,r,_]=soft.get_pixel((x*48/f.w) as u32,(y*48/f.h) as u32).0;
            let mix=|v:u8,u:u32|(v as u32*(255-a)+(u&255)*a)/255;
            *p=mix(b,*p)|(mix(g,*p>>8)<<8)|(mix(r,*p>>16)<<16);
        }
    }
}

pub struct Pipeline{
    pub settings:watch::Sender<Settings>,
    pub status:Arc<Mutex<&'static str>>,
    pub frames:watch::Receiver<Option<Arc<Frame>>>,
    worker:Option<tokio::task::JoinHandle<()>>,
}
impl Drop for Pipeline{fn drop(&mut self){if let Some(t)=self.worker.take(){t.abort()}}}
impl Pipeline{
    pub fn start(rt:&tokio::runtime::Runtime,mut source:watch::Receiver<Option<Arc<Frame>>>)->Self{
        let (settings,mut options)=watch::channel(Settings::default());
        let (out,frames)=watch::channel(None);
        let status=Arc::new(Mutex::new(""));
        let state=status.clone();
        let (input,mut rx)=tokio::sync::mpsc::channel::<(Settings,Arc<Frame>)>(1);
        rt.spawn_blocking(move||{
            let mut model=None;
            let mut failed=false;
            let mut mask=None;
            let mut last_mask=Instant::now()-Duration::from_secs(1);
            let mut size=(0,0);
            let mut timeline=Timeline::new();
            let mut previous=Settings::default();
            while let Some((s,original))=rx.blocking_recv(){
                if out.is_closed(){break}
                if previous!=s{
                    timeline=Timeline::new();
                    if s.mode==Mode::Delay{out.send_replace(None);}
                    previous=s;
                }
                if s.background==0{
                    model=None;mask=None;failed=false;
                    *state.lock().unwrap()="";
                }
                if s.mode==Mode::Normal&&!s.pixel&&!s.mono&&!s.negative&&s.background==0{
                    out.send_replace(Some(original));continue
                }
                let mut f=(*original).clone();
                if s.background!=0{
                    if failed{continue}
                    if model.is_none(){
                        *state.lock().unwrap()="Carregando recorte...";
                        model=Model::open(true).or_else(||Model::open(false));
                    }
                    if mask.is_none()||size!=(f.w,f.h)||last_mask.elapsed()>=Duration::from_millis(83){
                        let mut input=vec![0f32;3*N];
                        for i in 0..N{
                            let p=f.pixels[(i/256*f.h/256)*f.w+(i%256*f.w/256)];
                            input[i]=(p>>16&255) as f32/255.;
                            input[i+N]=(p>>8&255) as f32/255.;
                            input[i+2*N]=(p&255) as f32/255.;
                        }
                        let mut alpha=model.as_ref().and_then(|m|m.predict(&input));
                        if alpha.is_none() && model.as_ref().is_some_and(|m|m.1){
                            model=Model::open(false);alpha=model.as_ref().and_then(|m|m.predict(&input));
                        }
                        let Some(data)=alpha else{
                            failed=true;*state.lock().unwrap()="Recorte indisponível. Selecione Original.";
                            out.send_replace(None);continue
                        };
                        *state.lock().unwrap()=if model.as_ref().unwrap().1{"Recorte · DirectX"}else{"Recorte · CPU"};
                        mask=Some(Arc::new(data));size=(f.w,f.h);last_mask=Instant::now();
                    }
                    if s.background==1{f.mask=mask.clone()}else{blur(&mut f,mask.as_ref().unwrap());}
                }
                filter(&mut f,s);
                if let Some(result)=timeline.apply(f,s.mode,s.seconds,Instant::now()){out.send_replace(Some(Arc::new(result)));}
            }
        });
        let worker=rt.spawn(async move{
            let mut last=None;
            loop{
                tokio::select!{
                    r=source.changed()=>if r.is_err(){break},
                    r=options.changed()=>{if r.is_err(){break}last=None;}
                }
                let s=effective(*options.borrow());
                let now=Instant::now();
                if due(s,last,now){
                    let Some(f)=source.borrow().clone() else{continue};
                    if input.try_send((s,f)).is_ok(){last=Some(now)}
                }
            }
        });
        Self{frames,settings,status,worker:Some(worker)}
    }
}

#[test]
fn motion_and_color(){
    let start=Instant::now();
    let mut s=Settings{mono:true,negative:true,fps:2,..Default::default()};
    assert!(!due(s,Some(start),start+Duration::from_millis(999)));
    assert!(due(s,Some(start),start+Duration::from_secs(1)));
    s.freeze=true;
    assert!(!due(s,Some(start),start+Duration::from_secs(10)));
    let mut f=Frame{w:1,h:1,pixels:vec![0],mask:None};filter(&mut f,s);assert_eq!(f.pixels,[0xffffff]);
}
#[test]
fn winml_cpu_mask(){
    let model=Model::open(false).expect("CPU Windows ML");
    let m=model.predict(&vec![0.5;N*3]).expect("segmentation");
    assert_eq!(m.len(),N);
}
