#![cfg_attr(not(test),windows_subsystem="windows")]
#[path="../direct/gpu.rs"] mod gpu;
#[path="../direct/preview.rs"] mod preview;
#[path="../direct/obs.rs"] mod obs;
#[path="../direct/server.rs"] mod server;
#[path="../direct/video.rs"] mod video;
use server::{Server,Screen,PORT};
use minifb::{Window,Key,KeyRepeat};
use font8x8::{BASIC_FONTS,UnicodeFonts};
use tokio::sync::mpsc;
use anyhow::{Result,ensure};

#[cfg(windows)]
fn limit()->Result<()> {
    use windows_sys::Win32::System::{JobObjects::*,Threading::GetCurrentProcess};
    unsafe {
        let job=CreateJobObjectW(std::ptr::null(),std::ptr::null());
        let mut info:JOBOBJECT_EXTENDED_LIMIT_INFORMATION=std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_PROCESS_MEMORY;
        info.ProcessMemoryLimit=768<<20;
        // Keep this single job handle alive for the lifetime of the process.
        ensure!(!job.is_null() && SetInformationJobObject(job,JobObjectExtendedLimitInformation,
            &info as *const _ as _,std::mem::size_of_val(&info) as u32)!=0 &&
            AssignProcessToJobObject(job,GetCurrentProcess())!=0);
    }
    Ok(())
}

fn panel(win:&mut Window,lines:&[String])->Result<()>{
    let mut pixels=vec![0x0b1018;960*540];
    for (row,s) in lines.iter().take(10).enumerate(){
        for (col,c) in s.chars().take(56).enumerate(){
            if let Some(g)=BASIC_FONTS.get(c){
                for y in 0..16 {for x in 0..16 {
                    if g[y/2] & (1<<(x/2))!=0 {
                        pixels[(50+row*46+y)*960+32+col*16+x]=if row<2{0x61dfc4}else{0xdbe7fa};
                    }
                }}
            }
        }
    }
    win.update_with_buffer(&pixels,960,540)?;
    Ok(())
}

#[link(name="user32")]
extern "system" { fn IsIconic(hwnd:*mut std::ffi::c_void)->i32; }

fn main()->Result<()>{
    let mut win=Window::new("LAN Webcam | Rust | S parar | Esc sair",960,540,minifb::WindowOptions{
        resize:true,scale_mode:minifb::ScaleMode::AspectRatioStretch,..Default::default()
    })?;
    win.set_target_fps(60);
    #[cfg(windows)]
    if limit().is_err(){
        while win.is_open() && !win.is_key_down(Key::Escape){
            panel(&mut win,&["Falha ao limitar memoria. Receptor desativado.".into()])?;
        }
        return Ok(())
    }
    let mut ips:Vec<_>=if_addrs::get_if_addrs()?.into_iter().filter_map(|i|match i.addr{
        if_addrs::IfAddr::V4(v) if v.ip.is_private()=>Some((v.ip,v.netmask)),_=>None
    }).collect();
    ips.sort();ips.dedup();
    let mut i=0;
    while win.is_open() && !win.is_key_down(Key::Escape){
        if ips.is_empty(){panel(&mut win,&["Conecte o PC a rede local e abra novamente.".into()])?;continue}
        if ips.len()==1 || win.is_key_pressed(Key::Enter,KeyRepeat::No){break}
        if win.is_key_pressed(Key::Right,KeyRepeat::No){i=(i+1)%ips.len();}
        panel(&mut win,&["Selecione a rede do celular".into(),ips[i].0.to_string(),"Seta direita para trocar. Enter para iniciar.".into()])?;
    }
    if !win.is_open() || win.is_key_down(Key::Escape){return Ok(())}
    let (ip,mask)=ips[i];
    let rt=tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    let bridge=rt.block_on(obs::Bridge::bind(8272)).ok();
    let title="LAN Webcam | Rust | O copiar URL OBS | S parar | Esc sair";
    win.set_title(if bridge.is_some(){title}else{"LAN Webcam | OBS indisponivel: confira a porta 8272"});
    let (ui,mut events)=mpsc::unbounded_channel();
    let (stop,rx)=mpsc::channel(1);
    let task=rt.spawn(async move {
        if let Ok(server)=Server::bind(ip,mask,PORT,ui.clone(),rx).await{
            let _=server.run().await;
        }
        let _=ui.send(Screen::Fatal);
    });
    let mut confirm=None;
    let mut video=None;
    let mut scaled=Vec::new();
    let mut settings=None;
    let mut paused=false;
    let mut next_preview=std::time::Instant::now();
    let mut notice=None;
    let mut shown=None;
    let mut active=false;
    while win.is_open() && !win.is_key_down(Key::Escape){
        if let Ok(event)=events.try_recv(){
            confirm=None;video=None;active=false;settings=None;paused=false;notice=None;
            shown=None;
            if bridge.is_some(){win.set_title(title);}
            if let Some(b)=&bridge{b.set(None);}
            let lines=match event{
                Screen::Idle(pin,hash,status)=>vec![format!("LAN Webcam   {ip}"),format!("PIN   {pin}"),
                    "Use um novo pareamento no Android.".into(),"Confira o SHA-256 antes de aceitar".into(),
                    hash[..32].into(),hash[32..].into(),status],
                Screen::Confirm(addr,tx)=>{confirm=Some(tx);vec![format!("Pedido de {addr}"),"A aceitar    N recusar".into()]},
                Screen::Video(rx,rate,health)=>{settings=Some((rate,health));if let Some(b)=&bridge{b.set(Some(rx.clone()));}video=Some(rx);active=true;vec!["Aguardando video H.264...".into()]},
                Screen::Fatal=>vec!["Receptor indisponivel.".into(),format!("Confira a porta {PORT} e feche outros receptores.")],
            };
            panel(&mut win,&lines)?;
            continue;
        }
        if win.is_key_pressed(Key::O,KeyRepeat::No){
            if let Some(b)=&bridge{
                let copied=arboard::Clipboard::new().and_then(|mut c|c.set_text(b.url.clone())).is_ok();
                notice=Some(std::time::Instant::now());
                shown=None;
                win.set_title(if copied{"LAN Webcam | URL OBS copiada | S parar | Esc sair"}else{"LAN Webcam | Erro ao copiar. Pressione O para tentar novamente"});
            }
        }
        let accept=win.is_key_pressed(Key::A,KeyRepeat::No);
        if accept || win.is_key_pressed(Key::N,KeyRepeat::No){
            if let Some(tx)=confirm.take(){let _=tx.send(accept);}
        }
        if active && win.is_key_pressed(Key::S,KeyRepeat::No){
            if let Some(b)=&bridge{b.set(None);}
            active=false;video=None;let _=stop.try_send(());
            panel(&mut win,&["Encerrando...".into()])?;
        }
        if active && win.is_key_pressed(Key::D,KeyRepeat::No){
            let info=gpu::status();
            let copied=arboard::Clipboard::new().and_then(|mut c|c.set_text(info)).is_ok();
            win.set_title(if copied{"Diagnostico GPU copiado"}else{"Falha ao copiar diagnostico"});
            notice=Some(std::time::Instant::now());
            shown=None;
        }
        if active && win.is_key_pressed(Key::P,KeyRepeat::No){
            paused=!paused;
            if paused{panel(&mut win,&["Previa pausada | P retomar | S parar video".into()])?;}
        }
        if let Some((rate,_))=&settings{
            for (key,kbps) in [Key::Key1,Key::Key2,Key::Key3,Key::Key4,Key::Key5].into_iter().zip(server::RATES){
                if win.is_key_pressed(key,KeyRepeat::No){rate.send_replace(kbps);}
            }
        }
        if let Some(rx)=video.as_mut(){
            if rx.has_changed().unwrap_or(false){
                let latest=rx.borrow_and_update().clone();
                if let Some(f)=latest{
                    let hw=video::HARDWARE.load(std::sync::atomic::Ordering::Relaxed);
                    let (rate,health)=settings.as_ref().unwrap();
                    let info=(hw,f.w,f.h,*rate.borrow(),health.borrow().clone(),paused);
                    if shown.as_ref()!=Some(&info) && !notice.is_some_and(|t|t.elapsed().as_secs()<2){
                        let mode=if hw{"D3D11"}else{"CPU"};
                        let obs=if bridge.is_some(){"O OBS"}else{"OBS indisponivel"};
                        win.set_title(&format!("LAN Webcam | {mode} {}x{} | {} kbps | {} | {obs} | D GPU | P previa | S parar",f.w,f.h,info.3,info.4));
                        shown=Some(info);
                    }
                    let now=std::time::Instant::now();
                    if paused || now<next_preview || unsafe{IsIconic(win.get_window_handle() as _)!=0}{
                        drop(f);
                        win.update();
                        continue;
                    }
                    next_preview=now+std::time::Duration::from_millis(65);
                    let (w,h)=win.get_size();
                    if let Some((width,height))=preview::fit(&f,w,h,&mut scaled){
                        win.update_with_buffer(&scaled,width,height)?;
                    }else{
                        win.update();
                    }
                    continue;
                }
            }
        }
        win.update();
    }
    drop(bridge);
    drop(stop);drop(confirm);
    rt.block_on(async{let _=tokio::time::timeout(std::time::Duration::from_secs(2),task).await;});
    rt.shutdown_timeout(std::time::Duration::from_secs(1));
    Ok(())
}

#[cfg(test)]
#[path="../direct/tests.rs"] mod tests;
