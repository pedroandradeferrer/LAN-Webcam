use eframe::egui;
use global_hotkey::{GlobalHotKeyManager,GlobalHotKeyEvent,HotKeyState,hotkey::{Code,HotKey,Modifiers}};
use tray_icon::{TrayIconBuilder,TrayIcon,menu::{Menu,MenuEvent,MenuItem}};
use std::time::Instant;
pub struct Shell{
    tray:Option<TrayIcon>,open:MenuItem,quit:MenuItem,
    hotkeys:Option<GlobalHotKeyManager>,key:Option<HotKey>,pub hidden:bool,
}
impl Shell{
    pub fn new(icon:egui::IconData,ctx:egui::Context)->Self{
        let menu=Menu::new();
        let open=MenuItem::new("Abrir LAN Webcam",true,None);
        let quit=MenuItem::new("Sair",true,None);
        let tray=menu.append_items(&[&open,&quit]).ok().and_then(|_|{
            let img=tray_icon::Icon::from_rgba(icon.rgba,icon.width,icon.height).ok()?;
            TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("LAN Webcam").with_icon(img).build().ok()
        });
        let quit_id=quit.id().clone();
        let open_id=open.id().clone();
        let wake=ctx.clone();
        MenuEvent::set_event_handler(Some(move|event:MenuEvent|{
            if event.id==quit_id{wake.send_viewport_cmd(egui::ViewportCommand::Close)}
            if event.id==open_id{
                wake.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                wake.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                wake.send_viewport_cmd(egui::ViewportCommand::Focus);
                RESTORE.store(true,std::sync::atomic::Ordering::Release);
            }
            wake.request_repaint();
        }));
        GlobalHotKeyEvent::set_event_handler(Some(move|event:GlobalHotKeyEvent|{
            if event.state==HotKeyState::Pressed{
                TOGGLE.store(true,std::sync::atomic::Ordering::Release);
                ctx.request_repaint();
            }
        }));
        Self{tray,open,quit,hotkeys:GlobalHotKeyManager::new().ok(),key:None,hidden:false}
    }
    pub fn enabled(&self)->bool{self.tray.is_some()}
    pub fn hotkey(&self)->bool{self.key.is_some()}
    pub fn register(&mut self,on:bool)->bool{
        let Some(m)=self.hotkeys.as_ref() else{return false};
        if let Some(k)=self.key.take(){let _=m.unregister(k);}
        if on{
            let k=HotKey::new(Some(Modifiers::CONTROL),Code::F1);
            if m.register(k).is_err(){return false}
            self.key=Some(k);
        }
        true
    }
    pub fn events(&mut self)->bool{
        use std::sync::atomic::Ordering;
        if RESTORE.swap(false,Ordering::AcqRel){self.hidden=false}
        TOGGLE.swap(false,Ordering::AcqRel)
    }
}
impl Drop for Shell{
    fn drop(&mut self){
        let _=self.register(false);
        let _=(&self.open,&self.quit);
    }
}
static RESTORE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
static TOGGLE:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);

extern "C"{fn read_metrics(cpu:*mut f64,ram:*mut f64,gpu:*mut f64,decode:*mut f64);}
pub struct Metrics{pub cpu:f64,pub ram:f64,pub gpu:f64,pub decode:f64,pub fps:f64,time:Instant,count:u64}
impl Metrics{
    pub fn new()->Self{Self{cpu:0.,ram:0.,gpu:-1.,decode:-1.,fps:0.,time:Instant::now(),count:0}}
    pub fn tick(&mut self){
        let dt=self.time.elapsed().as_secs_f64();
        if dt<1.0{return}
        let count=super::video::COUNT.load(std::sync::atomic::Ordering::Relaxed);
        self.fps=(count-self.count)as f64/dt;
        self.count=count;self.time=Instant::now();
        unsafe{read_metrics(&mut self.cpu,&mut self.ram,&mut self.gpu,&mut self.decode)}
    }
}
