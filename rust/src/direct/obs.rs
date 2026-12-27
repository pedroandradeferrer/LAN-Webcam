use super::video::Frame;
use axum::{extract::State,http::{HeaderMap,StatusCode},response::{Html,IntoResponse,Response},routing::get,Router};
use std::sync::{Arc,Mutex};
use tokio::sync::{watch,Semaphore};

type Source=watch::Receiver<Option<Arc<Frame>>>;
#[derive(Clone)]
struct Output {
    #[cfg(test)] probe:Arc<Mutex<Option<String>>>,
    source:Arc<Mutex<Option<Source>>>,
    encoder:Arc<Semaphore>,
    contact:Arc<Mutex<Option<std::time::Instant>>>,
    last:Arc<Mutex<(std::sync::Weak<Frame>,String)>>,
    host:String,
    auth:String,
}
pub struct Bridge {
    pub url:String,
    output:Output,
    task:tokio::task::JoinHandle<()>,
}
impl Bridge {
    pub async fn bind(port:u16)->std::io::Result<Self>{
        let listener=tokio::net::TcpListener::bind(("127.0.0.1",port)).await?;
        let host=listener.local_addr()?.to_string();
        let token=rand::random::<[u8;32]>().iter().map(|b|format!("{b:02x}")).collect::<String>();
        let url=format!("http://{host}/#{token}");
        let output=Output{
            #[cfg(test)] probe:Default::default(),
            contact:Default::default(),last:Default::default(),source:Default::default(),encoder:Arc::new(Semaphore::new(1)),host,auth:format!("Bearer {token}")};
        let app=Router::new().route("/",get(page)).route("/frame",get(frame));
        #[cfg(test)]
        let app=app.route("/pixel",get(|State(o):State<Output>,headers:HeaderMap| async move{
            if headers.get("authorization").and_then(|v|v.to_str().ok())==Some(&o.auth){
                *o.probe.lock().unwrap()=headers.get("x-pixels").and_then(|v|v.to_str().ok()).map(str::to_owned);
            }
            StatusCode::NO_CONTENT
        }));
        let app=app.with_state(output.clone());
        let task=tokio::spawn(async move{let _=axum::serve(listener,app).await;});
        Ok(Self{url,output,task})
    }
    pub fn active(&self)->bool{self.output.contact.lock().unwrap().is_some_and(|t|t.elapsed().as_secs()<3)}
    pub fn set(&self,source:Option<Source>){
        *self.output.source.lock().unwrap()=source;
    }
}
impl Drop for Bridge {
    fn drop(&mut self){self.set(None);self.task.abort();}
}
async fn page(State(o):State<Output>,headers:HeaderMap)->Response{
    if headers.get("host").and_then(|v|v.to_str().ok())!=Some(&o.host){return StatusCode::FORBIDDEN.into_response()}
    #[cfg(not(test))]
    let html=include_str!("obs.html");
    #[cfg(test)]
    let html=concat!(include_str!("obs.html"),r#"<script>
    const probe=setInterval(()=>{
      const p=ctx.getImageData(0,0,1,1).data;
      const a=ctx.getImageData(31,0,1,1).data[3];
      const reading=[canvas.width,canvas.height,p[0],p[1],p[2],p[3],a].join(',');
      fetch('/pixel',{headers:{Authorization:headers.Authorization,'X-Pixels':reading}});
    },100);
    </script>"#);
    ([("cache-control","no-store"),("referrer-policy","no-referrer"),
        ("content-security-policy","default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'")],
        Html(html)).into_response()
}
async fn frame(State(o):State<Output>,headers:HeaderMap)->Response{
    if headers.get("host").and_then(|v|v.to_str().ok())!=Some(&o.host) ||
       headers.get("authorization").and_then(|v|v.to_str().ok())!=Some(&o.auth){
        return StatusCode::FORBIDDEN.into_response()
    }
    *o.contact.lock().unwrap()=Some(std::time::Instant::now());
    let Ok(permit)=o.encoder.clone().try_acquire_owned() else{return StatusCode::TOO_MANY_REQUESTS.into_response()};
    let Some(mut rx)=o.source.lock().unwrap().clone() else{return StatusCode::NO_CONTENT.into_response()};
    if rx.has_changed().is_err(){return StatusCode::NO_CONTENT.into_response()}
    let Some(f)=rx.borrow_and_update().clone() else{return StatusCode::NO_CONTENT.into_response()};
    let weak=Arc::downgrade(&f);
    {
        let last=o.last.lock().unwrap();
        if last.0.ptr_eq(&weak) && headers.get("if-none-match").and_then(|v|v.to_str().ok())==Some(last.1.as_str()){
            return StatusCode::NOT_MODIFIED.into_response()
        }
    }
    let mime=if f.mask.is_some(){"application/octet-stream"}else{"image/jpeg"};
    let result=tokio::task::spawn_blocking(move||{
        let _permit=permit;
        let mut jpg=Vec::new();
        if let Some(mask)=&f.mask{jpg.extend_from_slice(mask);}
        let rgb:&[u8]=bytemuck::cast_slice(&f.pixels);
        jpeg_encoder::Encoder::new(&mut jpg,90).encode(rgb,f.w as u16,f.h as u16,jpeg_encoder::ColorType::Bgra)?;
        Ok::<_,jpeg_encoder::EncodingError>(jpg)
    }).await;
    if !o.source.lock().unwrap().as_ref().is_some_and(|current|current.same_channel(&rx)) || rx.has_changed().is_err(){
        return StatusCode::NO_CONTENT.into_response()
    }
    match result{
        Ok(Ok(data))=>{
            let tag=format!("\"{:016x}\"",rand::random::<u64>());
            *o.last.lock().unwrap()=(weak,tag.clone());
            ([("content-type",mime),("cache-control","no-store"),("etag",tag.as_str())],data).into_response()
        },
        _=>StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use tokio::io::{AsyncReadExt,AsyncWriteExt};
    async fn request(b:&Bridge,path:&str,auth:&str)->Vec<u8>{
        let host=&b.output.host;
        let mut stream=tokio::net::TcpStream::connect(host).await.unwrap();
        stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: {auth}\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
        let mut bytes=vec![];
        stream.read_to_end(&mut bytes).await.unwrap();
        bytes
    }
    #[tokio::test]
    async fn browser_source(){
        let b=Bridge::bind(0).await.unwrap();
        let auth=&b.output.auth;
        let page=request(&b,"/","none").await;
        assert!(String::from_utf8_lossy(&page).contains("createImageBitmap"));
        assert!(request(&b,"/frame","Bearer wrong").await.starts_with(b"HTTP/1.1 403"));
        assert!(request(&b,"/frame",auth).await.starts_with(b"HTTP/1.1 204"));
        let (tx,rx)=watch::channel(None);
        b.set(Some(rx));
        for pixel in [0xff0000u32,0x0000ff]{
            tx.send_replace(Some(Arc::new(Frame{mask:None,w:32,h:64,pixels:vec![pixel;32*64]})));
            let bytes=request(&b,"/frame",auth).await;
            assert!(bytes.starts_with(b"HTTP/1.1 200"));
            let tag=b.output.last.lock().unwrap().1.clone();
            let unchanged=request(&b,"/frame",&format!("{auth}\r\nIf-None-Match: {tag}")).await;
            assert!(unchanged.starts_with(b"HTTP/1.1 304"));
            let offset=bytes.windows(4).position(|x|x==b"\r\n\r\n").unwrap()+4;
            let img=image::load_from_memory(&bytes[offset..]).unwrap().into_rgb8();
            assert_eq!(img.dimensions(),(32,64));
            let c=img.get_pixel(0,0);
            assert!(if pixel==255{c[2]>240 && c[0]<10}else{c[0]>240 && c[2]<10});
        }
        let busy=b.output.encoder.acquire().await.unwrap();
        assert!(request(&b,"/frame",auth).await.starts_with(b"HTTP/1.1 429"));
        drop(busy);
        b.set(None);
        assert!(request(&b,"/frame",auth).await.starts_with(b"HTTP/1.1 204"));
    }
}

#[cfg(test)]
#[tokio::test]
async fn chromium_canvas(){
    use std::time::Duration;
    let b=Bridge::bind(0).await.unwrap();
    let alpha=Arc::new((0..65536).map(|i|if i%256<128{255u8}else{0}).collect());
    let (_tx,rx)=watch::channel(Some(Arc::new(Frame{mask:Some(alpha),w:32,h:64,pixels:vec![0xff0000;2048]})));
    b.set(Some(rx));
    let profile=std::env::temp_dir().join(format!("lan-test-{}",rand::random::<u64>()));
    let mut command=tokio::process::Command::new(r"C:\Program Files\Google\Chrome\Application\chrome.exe")
        .args(["--headless","--no-first-run","--disable-background-networking","--disable-gpu"])
        .arg(format!("--user-data-dir={}",profile.display())).arg(&b.url)
        .kill_on_drop(true).spawn().unwrap();
    let mut last=None;
    for _ in 0..120{
        tokio::time::sleep(Duration::from_millis(100)).await;
        last=b.output.probe.lock().unwrap().clone();
        if let Some(line)=&last{
            let values:Vec<u32>=line.split(',').filter_map(|v|v.parse().ok()).collect();
            if let [32,64,241..=255,0..=9,0..=9,255,0]=values.as_slice(){
                println!("Chromium width,height,RGBA,alpha_right: {line}");
                let _=command.kill().await;
                return;
            }
        }
    }
    let _=command.kill().await;
    panic!("Unexpected width,height,RGBA,alpha_right: {last:?}");
}
