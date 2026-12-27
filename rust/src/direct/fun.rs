use super::video::Frame;
use std::{collections::VecDeque,sync::Arc,time::{Duration,Instant}};

#[derive(Clone,Copy,Debug,Default,PartialEq)]
pub enum Mode{#[default] Normal,Dvd,Security,Dialup,Slides,Delay}
impl Mode{
    pub fn label(self)->&'static str{match self{
        Self::Normal=>"Sem preset",Self::Dvd=>"DVD",Self::Security=>"Segurança",
        Self::Dialup=>"Discada",Self::Slides=>"Slides",Self::Delay=>"Atraso"
    }}
}
pub const MODES:[Mode;6]=[Mode::Normal,Mode::Dvd,Mode::Security,Mode::Dialup,Mode::Slides,Mode::Delay];

fn resize(f:&Frame,max:usize)->Frame{
    let scale=f.w.max(f.h).div_ceil(max).max(1);
    let (w,h)=((f.w/scale).max(1),(f.h/scale).max(1));
    let pixels=(0..w*h).map(|i|f.pixels[(i/w*scale)*f.w+i%w*scale]).collect();
    Frame{w,h,pixels,mask:f.mask.clone()}
}

fn bounce(t:usize,n:usize)->usize{let n=n.max(1);n.abs_diff(t%(2*n))}
fn dvd(f:&mut Frame,t:usize){
    let (w,h)=(f.w,f.h);
    let (dw,dh)=((w/3).max(1),(h/3).max(1));
    let left=bounce(t/12,170);
    let top=bounce(t/17,170);
    let mut alpha=vec![0;65536];
    for y in 0..85{for x in 0..85{
        alpha[(top+y)*256+left+x]=f.mask.as_ref().map_or(255,|a|a[y*3*256+x*3]);
    }}
    let mut pixels=vec![0;w*h];
    for y in 0..dh{for x in 0..dw{
        pixels[(y+top*h/256)*w+x+left*w/256]=f.pixels[y*3*w+x*3];
    }}
    f.mask=Some(Arc::new(alpha));f.pixels=pixels;
}
fn stamp(f:&mut Frame){
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    #[link(name="kernel32")]
    extern "system"{fn GetLocalTime(now:*mut SYSTEMTIME);}
    let mut now=unsafe{std::mem::zeroed()};
    unsafe{GetLocalTime(&mut now)};
    let digits=[0x7b6fu16,0x2492,0x73e7,0x73cf,0x5bc9,0x79cf,0x79ef,0x7249,0x7bef,0x7bcf,0x0410];
    let s=(f.w/215).max(1);
    if f.w<38*s||f.h<11*s{return}
    let clock=format!("{:02}:{:02}:{:02}",now.wHour,now.wMinute,now.wSecond);
    for (idx,ch) in clock.bytes().enumerate(){
        let glyph=digits[(ch-b'0') as usize];
        for y in 0..5*s{for x in 0..3*s{
            let on=glyph&(1<<(14-3*(y/s)-x/s))!=0;
            let i=(y+3*s)*f.w+(idx*4+3)*s+x;
            f.pixels[i]=if on{0xffffff}else{0};
            if let Some(mask)=f.mask.as_mut(){Arc::make_mut(mask)[(i/f.w*256/f.h)*256+i%f.w*256/f.w]=255;}
        }}
    }
}
pub struct Timeline{
    pub start:Instant,
    queue:VecDeque<(Instant,Frame)>,
    slide:Option<Frame>,previous:Option<Frame>,index:usize,
}
impl Timeline{
    pub fn new()->Self{Self{start:Instant::now(),queue:VecDeque::new(),slide:None,previous:None,index:0}}
    pub fn apply(&mut self,mut f:Frame,m:Mode,seconds:u8,now:Instant)->Option<Frame>{
        let t=now.duration_since(self.start).as_millis() as usize;
        match m{
            Mode::Normal|Mode::Dialup=>(),
            Mode::Dvd=>dvd(&mut f,t),
            Mode::Security=>stamp(&mut f),
            Mode::Delay=>{
                let duration=Duration::from_secs(seconds.clamp(1,3) as u64);
                while self.queue.len()>=32{self.queue.pop_front();}
                self.queue.push_back((now,resize(&f,480)));
                let mut result=None;
                while self.queue.front().is_some_and(|(time,_)|now.duration_since(*time)>=duration){
                    result=self.queue.pop_front().map(|(_,image)|image);
                }
                return result;
            }
            Mode::Slides=>{
                if self.slide.is_none()||t/1000!=self.index{
                    self.index=t/1000;self.previous=self.slide.take();self.slide=Some(f);
                }
                let mut current=self.slide.as_ref().unwrap().clone();
                if let Some(old)=&self.previous{
                    if (old.w,old.h)==(current.w,current.h) && t%1000<250{
                        let edge=current.w*(t%1000)/250;
                        for (a,b) in current.pixels.chunks_exact_mut(current.w).zip(old.pixels.chunks_exact(old.w)){
                            a[edge..].copy_from_slice(&b[edge..]);
                        }
                        if let (Some(mask),Some(prev))=(&mut current.mask,&old.mask){
                            let x=256*(t%1000)/250;
                            for (a,b) in Arc::make_mut(mask).chunks_exact_mut(256).zip(prev.chunks_exact(256)){
                                a[x..].copy_from_slice(&b[x..]);
                            }
                        }
                    }
                }
                return Some(current)
            }
        }
        Some(f)
    }
}

#[test]
fn delay_is_bounded_and_dvd_stays_inside(){
    let f=Frame{w:64,h:128,pixels:vec![0xffffff;8192],mask:None};
    let mut state=Timeline::new();
    for i in 0..35{
        let now=state.start+Duration::from_millis(100*i);
        assert_eq!(state.apply(f.clone(),Mode::Delay,3,now).is_some(),i>=30);
        assert!(state.queue.len()<=32);
    }
    for t in [0,2000,2040,2890,4080]{
        let mut image=f.clone();dvd(&mut image,t);
        assert_eq!(image.mask.unwrap().iter().filter(|v|**v==255).count(),85*85);
    }
}
