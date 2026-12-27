use std::{ffi::c_void,ptr::NonNull};
extern "C" {
    fn gpu_status()->*const std::ffi::c_char;
    fn gpu_open(w:u32,h:u32)->*mut c_void;
    fn gpu_close(p:*mut c_void);
    fn gpu_push(p:*mut c_void,data:*const u8,n:u32,dst:*mut u8,cap:u32,size:*mut u32)->i32;
}

// The MFT, D3D context and COM apartment stay on the same decoder thread.
pub struct Gpu { handle:NonNull<c_void>, nv12:Vec<u8>, pending:u32 }
impl Drop for Gpu{
    fn drop(&mut self){unsafe{gpu_close(self.handle.as_ptr())}}
}
static DETAIL:std::sync::Mutex<String>=std::sync::Mutex::new(String::new());
pub fn status()->String{DETAIL.lock().unwrap().clone()}
fn report(stage:&str){
    // Copy the thread-local diagnostic before releasing the decoder thread.
    let info=unsafe{std::ffi::CStr::from_ptr(gpu_status())}.to_string_lossy();
    let message=format!("{stage} {info}");
    #[cfg(test)] println!("GPU {message}");
    *DETAIL.lock().unwrap()=message;
}
impl Gpu{
    pub fn new(w:usize,h:usize)->Option<Self>{
        let ptr=unsafe{gpu_open(w as u32,h as u32)};
        report(&format!("{w}x{h} {}",if ptr.is_null(){"init failed"}else{"init"}));
        let handle=NonNull::new(ptr)?;
        Some(Self{handle,nv12:vec![0;1920*1088*3/2],pending:0})
    }
    pub fn decode(&mut self,data:&[u8],rgb:&mut Vec<u8>)->Result<Option<(usize,usize)>,()>{
        if data.is_empty() || data.len()>4*1024*1024{return Err(())}
        let mut dims=[0u32;2];
        // gpu_push borrows both slices for this call only and checks output capacity.
        let result=unsafe{gpu_push(self.handle.as_ptr(),data.as_ptr(),data.len() as u32,
            self.nv12.as_mut_ptr(),self.nv12.len() as u32,dims.as_mut_ptr())};
        self.pending+=1;
        if result==0 && self.pending<24{return Ok(None)}
        if result!=1{report(if result==0{"timeout"}else{"decode failed"});return Err(())}
        self.pending=0;
        let [w,h]=dims.map(|n|n as usize);
        if w==0 || h==0 || w>1920 || h>1920 || (w|h)&1!=0 || w*h>1920*1088{return Err(())}
        convert(&self.nv12,w,h,rgb);
        Ok(Some((w,h)))
    }
}
fn convert(src:&[u8],w:usize,h:usize,rgb:&mut Vec<u8>){
    rgb.resize(w*h*3,0);
    let (y,uv)=src.split_at(w*h);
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
}
#[test]
fn nv12_levels(){
    let mut rgb=vec![];
    convert(&[16,235,235,16,128,128],2,2,&mut rgb);
    assert_eq!(rgb,[0,0,0,255,255,255,255,255,255,0,0,0]);
}
