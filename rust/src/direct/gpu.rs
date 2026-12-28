use std::{ffi::c_void,ptr::NonNull};
extern "C" {
    fn gpu_status()->*const std::ffi::c_char;
    fn gpu_open(w:u32,h:u32)->*mut c_void;
    fn gpu_is_amd(p:*mut c_void)->i32;
    fn gpu_close(p:*mut c_void);
    fn gpu_push(p:*mut c_void,data:*const u8,n:u32,dst:*mut u8,cap:u32,size:*mut u32)->i32;
}

// The MFT, D3D context and COM apartment stay on the same decoder thread.
pub struct Gpu {pub amd:bool, handle:NonNull<c_void>, nv12:Vec<u8>, pending:u32 }
impl Drop for Gpu{
    fn drop(&mut self){unsafe{gpu_close(self.handle.as_ptr())}}
}
static DETAIL:std::sync::Mutex<String>=std::sync::Mutex::new(String::new());
pub fn status()->String{
    format!("{} | {} | {} quadros", DETAIL.lock().unwrap(), super::video::mode(), super::video::DECODED.load(std::sync::atomic::Ordering::Relaxed))
}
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
        Some(Self{handle,amd:unsafe{gpu_is_amd(ptr)}!=0,nv12:vec![0;1920*1088*3/2],pending:0})
    }
    pub fn decode(&mut self,data:&[u8],pixels:&mut Vec<u32>)->Result<Option<(usize,usize)>,()>{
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
        convert(&self.nv12,w,h,pixels)?;
        Ok(Some((w,h)))
    }
}
pub(super) fn convert(src:&[u8],w:usize,h:usize,dst:&mut Vec<u32>)->Result<(),()>{
    if w==0||h==0||w>1920||h>1920||(w|h)&1!=0||w*h>1920*1088||src.len()<w*h*3/2{return Err(())}
    let (y,uv)=src[..w*h*3/2].split_at(w*h);
    dst.resize(w*h,0);
    let image=yuv::YuvBiPlanarImage{y_plane:y,y_stride:w as u32,uv_plane:uv,uv_stride:w as u32,
        width:w as u32,height:h as u32};
    yuv::yuv_nv12_to_bgra(&image,bytemuck::cast_slice_mut(dst),w as u32*4,
        yuv::YuvRange::Limited,yuv::YuvStandardMatrix::Bt601,yuv::YuvConversionMode::Balanced)
        .map_err(|_|())
}
#[test]
fn nv12_levels(){
    let mut pixels=vec![];
    convert(&[16,235,235,16,128,128],2,2,&mut pixels).unwrap();
    assert_eq!(pixels,[0xff000000,0xffffffff,0xffffffff,0xff000000]);
    assert!(convert(&[0;5],2,2,&mut pixels).is_err());
    assert!(convert(&[0;9],3,2,&mut pixels).is_err());
    convert(&[82,82,82,82,90,240],2,2,&mut pixels).unwrap();
    let [_,r,g,b]=pixels[0].to_be_bytes();
    assert!(r>248&&g<5&&b<5);
}
