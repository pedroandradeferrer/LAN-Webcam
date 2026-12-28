undefined
use super::video::Frame;
use eframe::egui::{Color32,ColorImage};

// Only the preview is reduced. Keep OBS and the effects pipeline at source resolution.
pub fn texture(f:&Frame)->ColorImage{
    let half=f.w.max(f.h)>960 && f.w%2==0 && f.h%2==0;
    let step=if half{2}else{1};
    let (w,h)=(f.w/step,f.h/step);
    let mut pixels=Vec::with_capacity(w*h);
    for y in 0..h{
        let i=y*step*f.w;
        let row=&f.pixels[i..i+step*f.w];
        for x in 0..w{
            let p=if half{
                let j=x*2;
                let (a,b,c,d)=(row[j],row[j+1],row[j+f.w],row[j+f.w+1]);
                let rb=(a&0xff00ff)+(b&0xff00ff)+(c&0xff00ff)+(d&0xff00ff);
                let g=(a&0xff00)+(b&0xff00)+(c&0xff00)+(d&0xff00);
                ((rb>>2)&0xff00ff)|((g>>2)&0xff00)
            }else{row[x]};
            let [_,r,g,b]=p.to_be_bytes();
            pixels.push(match &f.mask{
                None=>Color32::from_rgb(r,g,b),
                Some(m)=>Color32::from_rgba_unmultiplied(r,g,b,m[(y*256/h)*256+x*256/w]),
            });
        }
    }
    ColorImage{size:[w,h],pixels}
}

#[test]
fn portrait_preview_and_mask(){
    let mut f=Frame{w:1080,h:1920,pixels:vec![0xff804020;1080*1920],mask:None};
    let img=texture(&f);
    assert_eq!(img.size,[540,960]);
    assert_eq!(img.pixels[0],Color32::from_rgb(128,64,32));
    f.mask=Some(std::sync::Arc::new(vec![0;65536]));
    assert_eq!(texture(&f).pixels[0],Color32::TRANSPARENT);
    assert_eq!(f.pixels.len(),1080*1920);
}
