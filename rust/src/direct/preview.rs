use super::video::Frame;

fn mix(a:u32,b:u32,t:u32)->u32{
    let blend=|mask:u32|(((a&mask)*(256-t)+(b&mask)*t)>>8)&mask;
    blend(0xff00ff)|blend(0x00ff00)
}

fn coord(i:usize,input:usize,output:usize)->(usize,usize,u32){
    let pos=((2*i+1)*input*128/output).saturating_sub(128);
    let start=pos>>8;
    (start,(start+1).min(input-1),(pos&255) as u32)
}

// Render at client size so the Windows blitter never downsamples camera pixels.
pub fn fit(f:&Frame,w:usize,h:usize,dst:&mut Vec<u32>)->Option<(usize,usize)>{
    if w==0 || h==0 || w.saturating_mul(h)>16_777_216{return None}
    let dw=w.min(h*f.w/f.h).max(1);
    let dh=h.min(w*f.h/f.w).max(1);
    let left=(w-dw)/2;
    let top=(h-dh)/2;
    dst.resize(w*h,0);
    dst.fill(0);
    let xs:Vec<_>=(0..dw).map(|x|coord(x,f.w,dw)).collect();
    for y in 0..dh{
        let (a,b,t)=coord(y,f.h,dh);
        let row=&mut dst[(top+y)*w+left..][..dw];
        let upper=&f.pixels[a*f.w..][..f.w];
        let lower=&f.pixels[b*f.w..][..f.w];
        for (pixel,&(i,j,u)) in row.iter_mut().zip(&xs){
            *pixel=mix(mix(upper[i],upper[j],u),mix(lower[i],lower[j],u),t);
        }
    }
    Some((w,h))
}

#[test]
fn preview_blends_channels_and_centers_portrait(){
    let mut dst=vec![];
    let f=Frame{w:2,h:4,pixels:vec![0xff0000,0x0000ff,0xff0000,0x0000ff,0xffffff,0xffffff,0xffffff,0xffffff]};
    assert_eq!(fit(&f,3,2,&mut dst),Some((3,2)));
    assert_eq!(dst,[0,0x7f007f,0,0,0xffffff,0]);
    assert!(fit(&f,0,0,&mut dst).is_none());
}

#[test]
fn narrow_border_only(){
    let mut data=vec![0x503020;256*512];
    for row in data.chunks_exact_mut(256){row[..4].fill(0x008700);row[255]=0x00aa00;}
    super::video::repair_edges(&mut data,256,512);
    assert!(data.iter().all(|&p|p==0x503020));
    data.fill(0x008700);
    for row in data.chunks_exact_mut(256){row[10]=0xabcdef;}
    let original=data.clone();
    super::video::repair_edges(&mut data,256,512);
    assert_eq!(data,original);
}
