use anyhow::{Result,ensure};
use std::{net::Ipv4Addr,path::PathBuf,ptr::{null,null_mut}};
use windows_sys::Win32::{Foundation::LocalFree,Security::Cryptography::*};
use sha2::{Sha256,Digest};
use rand::Rng;

fn protect(input:&[u8],seal:bool)->Result<Vec<u8>>{
    ensure!(input.len()<65536);
    let src=CRYPT_INTEGER_BLOB{cbData:input.len() as u32,pbData:input.as_ptr() as _};
    let mut dst=CRYPT_INTEGER_BLOB{cbData:0,pbData:null_mut()};
    unsafe{
        let ok=if seal{
            CryptProtectData(&src,null(),null(),null_mut(),null(),CRYPTPROTECT_UI_FORBIDDEN,&mut dst)
        }else{
            CryptUnprotectData(&src,null_mut(),null(),null_mut(),null(),CRYPTPROTECT_UI_FORBIDDEN,&mut dst)
        };
        if ok==0{return Err(std::io::Error::last_os_error().into())}
        let bytes=std::slice::from_raw_parts(dst.pbData,dst.cbData as usize).to_vec();
        LocalFree(dst.pbData as _);
        Ok(bytes)
    }
}
#[derive(serde::Serialize,serde::Deserialize)]
pub struct Trust{
    pub key:Vec<u8>,pub cert:Vec<u8>,ip:Ipv4Addr,
    pub pin:Option<String>,pub device:Option<[u8;32]>,
    #[serde(skip)] path:Option<PathBuf>,
}
pub fn pin()->String{rand::thread_rng().gen_range(100000..1000000).to_string()}
impl Trust{
    pub fn load(ip:Ipv4Addr)->Result<Self>{
        let path=if cfg!(test){None}else{
            let dir=PathBuf::from(std::env::var("LOCALAPPDATA")?).join("LanWebcamRust");
            std::fs::create_dir_all(&dir)?;
            Some(dir.join("pair.dpapi"))
        };
        let mut trust=if let Some(p)=path.as_ref().filter(|p|p.exists()){
            serde_json::from_slice::<Self>(&protect(&std::fs::read(p)?,false)?)?
        }else{
            let pair=rcgen::generate_simple_self_signed(vec![ip.to_string()])?;
            Self{key:pair.key_pair.serialize_der(),cert:pair.cert.der().to_vec(),ip,pin:None,device:None,path:None}
        };
        trust.path=path;
        if trust.ip!=ip{
            let key=rcgen::KeyPair::try_from(trust.key.as_slice())?;
            trust.cert=rcgen::CertificateParams::new(vec![ip.to_string()])?.self_signed(&key)?.der().to_vec();
            trust.ip=ip;
        }
        trust.save()?;
        Ok(trust)
    }
    pub fn save(&self)->Result<()>{
        if let Some(p)=&self.path{
            let tmp=p.with_extension("tmp");
            std::fs::write(&tmp,protect(&serde_json::to_vec(self)?,true)?)?;
            std::fs::rename(tmp,p)?;
        }
        Ok(())
    }
    pub fn remember(&mut self)->Result<String>{
        let token=rand::random::<[u8;32]>().iter().map(|b|format!("{b:02x}")).collect::<String>();
        self.device=Some(Sha256::digest(token.as_bytes()).into());
        self.save()?;Ok(token)
    }
    pub fn known(&self,token:&str)->bool{
        token.len()==64 && self.device==Some(Sha256::digest(token.as_bytes()).into())
    }
}
#[test]
fn sealed_pair(){
    let mut t=Trust::load(Ipv4Addr::LOCALHOST).unwrap();
    t.pin=Some(pin());
    let token=t.remember().unwrap();
    let data=serde_json::to_vec(&t).unwrap();
    let mut sealed=protect(&data,true).unwrap();
    assert_ne!(sealed,data);
    let mut saved:Trust=serde_json::from_slice(&protect(&sealed,false).unwrap()).unwrap();
    assert!(saved.known(&token));assert_eq!(saved.pin,t.pin);
    saved.device=None;assert!(!saved.known(&token));
    sealed[0]^=1;assert!(protect(&sealed,false).is_err());
}
