use super::{effects::{Pipeline,Settings,SPEEDS},gpu,obs,server::{Server,Screen,Decision,Manage,PORT,RATES},shell::{Shell,Metrics},video};
use eframe::egui::{self as e,Color32 as Color,RichText,Ui,Vec2};
use std::{net::Ipv4Addr,time::{Instant,Duration}};
use tokio::sync::{mpsc,watch,oneshot};
use serde_json::Value;
const TEAL:Color=Color::from_rgb(94,224,196);
const MUTED:Color=Color::from_rgb(151,171,194);
const CARD:Color=Color::from_rgb(19,28,40);
const INK:Color=Color::from_rgb(11,15,22);
const LINE:Color=Color::from_rgb(42,56,74);

fn card()->e::Frame{e::Frame::new().fill(CARD).inner_margin(18).stroke(e::Stroke::new(1.0f32,LINE)).corner_radius(12)}
fn section(ui:&mut Ui,text:&str){
    ui.label(RichText::new(text).size(11.).strong().color(MUTED));
    ui.add_space(3.);
}
fn primary(ui:&mut Ui,text:&str)->bool{
    ui.add_sized([ui.available_width(),36.],e::Button::new(RichText::new(text).strong().color(INK)).fill(TEAL).corner_radius(7)).clicked()
}
fn item(ui:&mut Ui,k:&str,v:String){
    ui.horizontal(|ui|{ui.label(RichText::new(k).color(MUTED));ui.with_layout(e::Layout::right_to_left(e::Align::Center),|ui|{ui.monospace(v);});});
}
fn text(v:&Value)->String{v.as_str().map(str::to_owned).unwrap_or_else(||v.to_string())}
struct Live{
    pipeline:Pipeline,rate:watch::Sender<u32>,health:watch::Receiver<String>,
    cmd:mpsc::Sender<(String,String)>,options:Value,values:Value,manual:bool,
}
pub struct App{
    rt:Option<tokio::runtime::Runtime>,shell:Shell,metrics:Metrics,
    obs:Option<obs::Bridge>,events:mpsc::UnboundedReceiver<Screen>,manage:mpsc::Sender<Manage>,stop:mpsc::Sender<()>,
    networks:Vec<(Ipv4Addr,Ipv4Addr)>,index:usize,started:bool,
    pin:String,hash:String,fixed:bool,known:bool,status:String,notice:Option<(String,Instant)>,
    approval:Option<(Ipv4Addr,oneshot::Sender<Decision>)>,live:Option<Live>,
    texture:Option<e::TextureHandle>,updated:Instant,paused:bool,
    settings:Settings,fx:bool,hidden_pin:bool,smoke:bool,
}
impl App{
    pub fn new(cc:&eframe::CreationContext<'_>,rt:tokio::runtime::Runtime,icon:e::IconData)->Self{
        let ctx=&cc.egui_ctx;
        let mut v=e::Visuals::dark();
        v.panel_fill=INK;v.window_fill=CARD;v.extreme_bg_color=INK;
        v.selection.bg_fill=Color::from_rgb(30,96,92);
        v.widgets.inactive.bg_fill=LINE;v.widgets.inactive.weak_bg_fill=LINE;
        v.widgets.hovered.weak_bg_fill=Color::from_rgb(41,75,83);
        v.hyperlink_color=TEAL;v.override_text_color=Some(Color::from_rgb(230,238,248));
        ctx.set_visuals(v);
        ctx.style_mut(|s|{
            s.spacing.item_spacing=Vec2::new(8.,9.);
            s.spacing.button_padding=Vec2::new(11.,7.);
            s.spacing.interact_size.y=28.;
            s.text_styles.insert(e::TextStyle::Body,e::FontId::proportional(14.));
            s.text_styles.insert(e::TextStyle::Button,e::FontId::proportional(14.));
        });
        let mut networks:Vec<_>=if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter_map(|i|match i.addr{
            if_addrs::IfAddr::V4(v) if v.ip.is_private()=>Some((v.ip,v.netmask)),_=>None
        }).collect();
        networks.sort();networks.dedup();
        let smoke=std::env::args().any(|arg|arg=="--check-ui");
        let mut app=Self{obs:if smoke{None}else{rt.block_on(obs::Bridge::bind(8272)).ok()},
            rt:Some(rt),shell:Shell::new(icon,ctx.clone()),metrics:Metrics::new(),networks,index:0,started:false,
            events:mpsc::unbounded_channel().1,manage:mpsc::channel(1).0,stop:mpsc::channel(1).0,
            pin:String::new(),hash:String::new(),fixed:false,known:false,status:String::new(),notice:None,
            approval:None,live:None,texture:None,updated:Instant::now(),paused:false,
            settings:Settings::default(),fx:false,hidden_pin:false,smoke};
        if app.networks.len()==1&&!smoke{app.start()}
        app
    }
    fn start(&mut self){
        let (ip,mask)=self.networks[self.index];
        let (ui,events)=mpsc::unbounded_channel();
        let (stop,rx)=mpsc::channel(1);
        let (manage,ctl)=mpsc::channel(4);
        self.stop=stop;self.events=events;self.manage=manage;self.started=true;
        self.rt.as_ref().unwrap().spawn(async move{
            if let Ok(mut srv)=Server::bind(ip,mask,PORT,ui.clone(),rx).await{
                srv.manage=ctl;
                let _=srv.run().await;
            }
            let _=ui.send(Screen::Fatal);
        });
    }
    fn notify(&mut self,msg:&str){self.notice=Some((msg.into(),Instant::now()));}
    fn clear(&mut self){
        self.approval=None;self.live=None;self.texture=None;self.paused=false;
        if let Some(b)=&self.obs{b.set(None)}
    }
    fn receive(&mut self){
        while let Ok(event)=self.events.try_recv(){
            match event{
                Screen::Idle(pin,hash,status,fixed,known)=>{
                    self.clear();self.pin=pin;self.hash=hash;self.status=status;self.fixed=fixed;self.known=known;
                },
                Screen::Confirm(ip,tx)=>self.approval=Some((ip,tx)),
                Screen::Video(src,rate,health,cmd)=>{
                    self.pin.clear();self.status.clear();self.approval=None;
                    let pipeline=Pipeline::start(self.rt.as_ref().unwrap(),src);
                    self.settings.freeze=false;
                    pipeline.settings.send_replace(self.settings);
                    if let Some(b)=&self.obs{b.set(Some(pipeline.frames.clone()));}
                    self.live=Some(Live{pipeline,rate,health,cmd,options:Value::Null,values:Value::Null,manual:false});
                },
                Screen::Controls(o,v,m)=>if let Some(l)=&mut self.live{l.options=o;l.values=v;l.manual=m;},
                Screen::Unsupported=>self.notify("Ajuste recusado pelo celular"),
                Screen::Fatal=>{self.clear();self.started=false;self.pin.clear();self.status="Falha na inicialização. Confira a porta 8273 e o armazenamento local.".into();}
            }
        }
    }
    fn copy_obs(&mut self,ctx:&e::Context){
        if let Some(b)=&self.obs{ctx.copy_text(b.url.clone());self.notify("URL do OBS copiada")}
    }
    fn stop(&mut self){if self.live.is_some(){let _=self.stop.try_send(());self.clear();}}
    fn tray(&mut self,ctx:&e::Context){
        if self.shell.enabled(){self.shell.hidden=true;ctx.send_viewport_cmd(e::ViewportCommand::Visible(false));}
    }
    fn left(&mut self,ui:&mut Ui,ctx:&e::Context){
        section(ui,"DISPOSITIVO");
        ui.label(RichText::new(if self.live.is_some(){"Android conectado"}else{"Aguardando celular"}).size(17.).strong());
        if let Some(l)=&self.live{
            let power=l.health.borrow().clone();
            if !power.is_empty(){ui.colored_label(TEAL,format!("Bateria   {power}"));}
        }
        ui.separator();section(ui,"REDE LOCAL");
        if self.networks.is_empty(){ui.label("Conecte o PC à rede e reabra o receptor.");}
        else if !self.started{
            e::ComboBox::from_id_salt("network").selected_text(self.networks[self.index].0.to_string()).show_ui(ui,|ui|{
                for (i,(ip,_)) in self.networks.iter().enumerate(){ui.selectable_value(&mut self.index,i,ip.to_string());}
            });
            if primary(ui,"Usar esta rede")&&!self.smoke{self.start()}
        }else{
            ui.label(RichText::new(self.networks[self.index].0.to_string()).size(19.).monospace());
            if !self.pin.is_empty(){
                ui.horizontal(|ui|{
                    ui.label(RichText::new(if self.hidden_pin{"••••••"}else{&self.pin}).size(25.).monospace().color(TEAL));
                    if ui.small_button(if self.hidden_pin{"Mostrar"}else{"Ocultar"}).clicked(){self.hidden_pin=!self.hidden_pin;}
                });
                ui.add_enabled_ui(self.approval.is_none() && self.pin!="------",|ui|{
                    let mut fixed=self.fixed;
                    if ui.checkbox(&mut fixed,"PIN permanente").changed(){let _=self.manage.try_send(Manage::Fixed(fixed));}
                    if ui.button("Gerar novo PIN").clicked(){let _=self.manage.try_send(Manage::New);}
                    if self.known && ui.button("Revogar autorização").clicked(){let _=self.manage.try_send(Manage::Forget);}
                });
            }
            ui.collapsing("Certificado SHA-256",|ui|{for line in self.hash.as_bytes().chunks(16){ui.monospace(String::from_utf8_lossy(line).to_string());}});
        }
        ui.separator();section(ui,"DESEMPENHO");
        item(ui,"CPU",format!("{:.1}%",self.metrics.cpu));
        item(ui,"GPU vídeo",if self.metrics.decode<0.{"—".into()}else{format!("{:.2}%",self.metrics.decode)});
        item(ui,"GPU máx.",if self.metrics.gpu<0.{"—".into()}else{format!("{:.1}%",self.metrics.gpu)});
        item(ui,"Privada",format!("{:.0} MiB",self.metrics.ram));
        if self.live.is_some(){
            if ui.link("Copiar diagnóstico GPU").clicked(){ctx.copy_text(format!("{} | Video {:.2}% | {:.0} MiB",gpu::status(),self.metrics.decode,self.metrics.ram));self.notify("Diagnóstico copiado")}
        }
        ui.separator();
        if ui.add_enabled(self.shell.enabled(),e::Button::new("Enviar à bandeja")).clicked(){self.tray(ctx);}
    }
    fn right(&mut self,ui:&mut Ui){
        section(ui,"CÂMERA");
        if let Some(l)=&mut self.live{
            let mut manual=l.manual;
            if ui.checkbox(&mut manual,"Configuração manual").changed(){
                let _=l.cmd.try_send(("manual".into(),if manual{"1"}else{"0"}.into()));
            }
            for (key,label) in [("lens","Lente"),("profile","Resolução e FPS"),("zoom","Zoom"),("focus","Foco · -1 automático"),("rotation","Rotação"),("ev","Exposição"),("iso","ISO · 0 automático"),("ms","Obturador (ms)"),("wb","Balanço de branco") ]{
                let o=&l.options[key];
                if o.is_null(){continue}
                let mut selected=text(&l.values[key]);
                ui.label(label);
                let mut send=false;
                if let Some(list)=o.as_array(){
                    e::ComboBox::from_id_salt(key).width(ui.available_width()).selected_text(&selected).show_ui(ui,|ui|{
                        for v in list.iter().take(80){send|=ui.selectable_value(&mut selected,text(v),text(v)).changed();}
                    });
                }else if let (Some(min),Some(max),Some(step),Some(mut value))=(o["min"].as_f64(),o["max"].as_f64(),o["step"].as_f64(),l.values[key].as_f64()){
                    if min<max&&step>=0.0001&&max<=100000.&&min>=-100000.{
                        let response=ui.add(e::Slider::new(&mut value,min..=max).step_by(step));
                        if response.changed(){l.values[key]=serde_json::json!(value);}
                        send=response.drag_stopped()||response.changed()&&!response.dragged();selected=value.to_string();
                    }
                }
                if send{let _=l.cmd.try_send((key.into(),selected));}
            }
            ui.separator();section(ui,"LIMITE DE BITRATE");
            let mut rate=*l.rate.borrow();
            e::ComboBox::from_id_salt("rate").width(ui.available_width()).selected_text(format!("{} Mbps",rate as f32/1000.)).show_ui(ui,|ui|{
                for v in RATES{if ui.selectable_value(&mut rate,v,format!("{} Mbps",v as f32/1000.)).changed(){l.rate.send_replace(v);}}
            });
        }else{ui.label("As opções da lente aparecem ao conectar.");}
        ui.separator();section(ui,"EFEITOS");
        background(ui,&mut self.settings);
        if primary(ui,"Painel de efeitos"){self.fx=true}
        if let Some(l)=&self.live{
            let msg=*l.pipeline.status.lock().unwrap();
            if !msg.is_empty(){ui.label(msg);}
            ui.separator();
            if ui.button(RichText::new("Desconectar").color(Color::LIGHT_RED)).clicked(){self.stop()}
        }
    }
    fn center(&mut self,ui:&mut Ui,ctx:&e::Context){
        let height=(ui.available_height()-145.).max(215.);
        e::Frame::new().fill(Color::from_rgb(5,9,14)).corner_radius(12).show(ui,|ui|{
            let (rect,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),height),e::Sense::hover());
            ui.scope_builder(e::UiBuilder::new().max_rect(rect).layout(e::Layout::centered_and_justified(e::Direction::TopDown)),|ui|{
                if let Some((ip,_))=&self.approval{
                    let remote=*ip;
                    ui.vertical_centered(|ui|{
                        ui.add_space(height*0.15);
                        ui.heading("Permitir conexão?");
                        ui.label(format!("Celular em {remote}"));
                        ui.monospace(&self.hash[..32]);ui.monospace(&self.hash[32..]);
                        ui.label("Confira o certificado no celular.");
                        for (label,decision) in [("Aceitar uma vez",Decision::Allow),("Aceitar e lembrar",Decision::Remember),("Recusar",Decision::Deny)]{
                            if ui.button(label).clicked(){
                                if let Some((_,tx))=self.approval.take(){let _=tx.send(decision);}
                                break
                            }
                        }
                    });
                }else if self.live.is_none(){
                    ui.vertical_centered(|ui|{
                        ui.add_space(height*0.37);
                        ui.label(RichText::new("Conecte seu celular").size(23.).strong());
                        ui.label("Abra o LAN Webcam no Android.");
                        ui.label("Use o IP e o PIN ou retome uma conexão salva.");
                        if !self.status.is_empty(){ui.colored_label(Color::LIGHT_RED,&self.status);}
                    });
                }else if self.paused{ui.label("Prévia pausada");}
                else if let Some(tex)=&self.texture{
                    let size=tex.size_vec2();let scale=(rect.width()/size.x).min(rect.height()/size.y);
                    let img=e::Rect::from_center_size(rect.center(),size*scale);
                    ui.painter().image(tex.id(),img,e::Rect::from_min_max(e::pos2(0.,0.),e::pos2(1.,1.)),Color::WHITE);
                }else{ui.label("Aguardando vídeo...");}
            });
        });
        ui.horizontal_wrapped(|ui|{
            if let Some(l)=&self.live{
                let mode=video::mode();
                if let Some(f)=l.pipeline.frames.borrow().as_ref(){
                    ui.monospace(format!("{} × {}   {:.0} FPS de entrada   {mode}",f.w,f.h,self.metrics.fps));
                }
                if ui.small_button(if self.paused{"Retomar"}else{"Pausar prévia"}).clicked(){self.paused=!self.paused;}
            }else{ui.colored_label(MUTED,"Sem vídeo");}
        });
        ui.add_space(4.);
        ui.separator();
        if let Some(b)=&self.obs{
            ui.colored_label(if b.active(){TEAL}else{MUTED},if b.active(){"Fonte local ativa"}else{"OBS Studio · Aguardando fonte"});
            if primary(ui,"Copiar URL para OBS"){self.copy_obs(ctx)}
            ui.small("No OBS, adicione uma fonte Navegador e cole a URL.");
        }else{ui.colored_label(Color::LIGHT_RED,"OBS indisponível. Confira a porta 8272.");}
    }
    fn preview(&mut self,ctx:&e::Context){
        if self.paused{self.texture=None;return}
        if self.updated.elapsed()<Duration::from_millis(65){return}
        let Some(l)=self.live.as_mut() else{return};
        let rx=&mut l.pipeline.frames;
        if self.texture.is_some()&&!rx.has_changed().unwrap_or(false){return}
        self.updated=Instant::now();
        let Some(f)=rx.borrow_and_update().clone() else{self.texture=None;return};
        let img=super::preview::texture(&f);
        if let Some(t)=self.texture.as_mut().filter(|t|t.size()==img.size){
            t.set_partial([0,0],img,e::TextureOptions::LINEAR);
        }else{self.texture=Some(ctx.load_texture("camera",img,e::TextureOptions::LINEAR));}
    }
    fn effects(&mut self,ctx:&e::Context){
        let mut open=self.fx;
        e::Window::new("Efeitos").open(&mut open).resizable(false).default_width(350.).show(ctx,|ui|{
            ui.label("As alterações valem para a prévia e o OBS.");
            ui.separator();
            background(ui,&mut self.settings);
            section(ui,"COR E IMAGEM");
            ui.horizontal(|ui|{
                ui.toggle_value(&mut self.settings.mono,"Preto e branco");
                ui.toggle_value(&mut self.settings.negative,"Negativo");
                ui.toggle_value(&mut self.settings.pixel,"Pixelizar");
            });
            ui.separator();section(ui,"DIVERSÃO");
            use super::fun::{Mode,MODES};
            ui.horizontal_wrapped(|ui|{
                for m in MODES{ui.selectable_value(&mut self.settings.mode,m,m.label());}
            });
            if self.settings.mode==Mode::Delay{
                self.settings.seconds=self.settings.seconds.clamp(1,3);
                ui.add(e::Slider::new(&mut self.settings.seconds,1..=3).suffix(" s"));
                ui.small("O atraso guarda até 32 quadros reduzidos na memória.");
            }
            ui.separator();section(ui,"STOP MOTION");
            ui.horizontal_wrapped(|ui|{
                for (fps,label) in SPEEDS{if ui.selectable_value(&mut self.settings.fps,fps,label).clicked()&&self.settings.mode!=Mode::Dvd{self.settings.mode=Mode::Normal;}}
            });
            ui.checkbox(&mut self.settings.freeze,"Congelar imagem");
            let mut key=self.shell.hotkey();
            if ui.checkbox(&mut key,"Ctrl + F1 global · alternar 1 FPS").changed()&&!self.shell.register(key){
                self.notify("Atalho indisponível");
            }
            ui.separator();
            if ui.button("Restaurar original").clicked(){self.settings=Settings::default();}
        });
        self.fx=open;
    }
}
fn background(ui:&mut Ui,s:&mut Settings){
    let labels=["Original","Remover fundo","Desfocar fundo"];
    e::ComboBox::from_id_salt("background").width(ui.available_width()).selected_text(labels[s.background as usize]).show_ui(ui,|ui|{
        for (n,label) in labels.iter().enumerate(){ui.selectable_value(&mut s.background,n as u8,*label);}
    });
}
impl eframe::App for App{
    fn update(&mut self,ctx:&e::Context,_:&mut eframe::Frame){
        self.receive();
        let old=self.settings;
        if self.shell.events(){if self.settings.mode!=super::fun::Mode::Dvd{self.settings.mode=super::fun::Mode::Normal;}self.settings.fps=if self.settings.fps==2{0}else{2}}
        let minimized=ctx.input(|i|i.viewport().minimized.unwrap_or(false));
        if self.shell.hidden||minimized{self.texture=None;}
        if !self.shell.hidden&&!minimized{
            self.metrics.tick();
            if !ctx.wants_keyboard_input(){
                if ctx.input(|i|i.key_pressed(e::Key::O)){self.copy_obs(ctx)}
                if ctx.input(|i|i.key_pressed(e::Key::S)){self.stop()}
                if ctx.input(|i|i.key_pressed(e::Key::P)){self.paused=!self.paused;}
                if ctx.input(|i|i.key_pressed(e::Key::D)){ctx.copy_text(format!("{} | Video {:.2}% | {:.0} MiB",gpu::status(),self.metrics.decode,self.metrics.ram));self.notify("Diagnóstico copiado")}
                if let Some(l)=&self.live{
                    for (k,n) in [e::Key::Num1,e::Key::Num2,e::Key::Num3,e::Key::Num4,e::Key::Num5].into_iter().zip(RATES){
                        if ctx.input(|i|i.key_pressed(k)){l.rate.send_replace(n);}
                    }
                }
            }
            self.preview(ctx);
            e::TopBottomPanel::top("header").frame(e::Frame::new().fill(INK).inner_margin(18)).show(ctx,|ui|{
                ui.horizontal(|ui|{
                    ui.label(RichText::new("LAN Webcam").size(22.).strong());
                    ui.label(RichText::new(format!("  {}   /   RUST",env!("CARGO_PKG_VERSION"))).monospace().color(MUTED));
                    if let Some((msg,t))=&self.notice{if t.elapsed().as_secs()<4{ui.colored_label(TEAL,msg);}}
                    ui.with_layout(e::Layout::right_to_left(e::Align::Center),|ui|{
                        ui.colored_label(TEAL,if self.live.is_some(){"●  Conectado"}else{"●  Em espera"});
                    });
                });
            });
            e::SidePanel::left("device").default_width(216.).width_range(185.0..=280.0).frame(card()).show(ctx,|ui|{
                e::ScrollArea::vertical().show(ui,|ui|self.left(ui,ctx));
            });
            e::SidePanel::right("settings").default_width(245.).width_range(205.0..=340.0).frame(card()).show(ctx,|ui|{
                e::ScrollArea::vertical().show(ui,|ui|self.right(ui));
            });
            e::CentralPanel::default().frame(e::Frame::new().inner_margin(15).fill(INK)).show(ctx,|ui|self.center(ui,ctx));
            if self.fx{self.effects(ctx)}
        }
        if old!=self.settings{if let Some(l)=&self.live{l.pipeline.settings.send_replace(self.settings);}}
        ctx.request_repaint_after(Duration::from_millis(if minimized||self.shell.hidden{350}else if self.live.is_some()&&!self.paused{64}else{150}));
        if self.smoke{ctx.send_viewport_cmd(e::ViewportCommand::Close);}
    }
}
impl Drop for App{
    fn drop(&mut self){
        self.clear();self.obs=None;
        let _=self.stop.try_send(());
        if let Some(rt)=self.rt.take(){rt.shutdown_timeout(Duration::from_secs(2));}
    }
}
