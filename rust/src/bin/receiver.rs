#![cfg_attr(not(test),windows_subsystem="windows")]
#[path="../direct/gpu.rs"] mod gpu;
#[path="../direct/obs.rs"] mod obs;
#[path="../direct/server.rs"] mod server;
#[path="../direct/video.rs"] mod video;
#[path="../direct/pair.rs"] mod pair;
#[path="../direct/fun.rs"] mod fun;
#[path="../direct/effects.rs"] mod effects;
#[path="../direct/desktop.rs"] mod desktop;
#[path="../direct/shell.rs"] mod shell;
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


fn main()->Result<()>{
    if std::env::args().any(|a|a=="--amf-notice"){println!("{}",include_str!("../../AMF-NOTICE.txt"));return Ok(())}
    limit()?;
    let runtime=tokio::runtime::Builder::new_multi_thread().worker_threads(3).enable_all().build()?;
    let icon=eframe::icon_data::from_png_bytes(include_bytes!("../../../native/assets/icon.png"))?;
    let mut options=eframe::NativeOptions{
        viewport:eframe::egui::ViewportBuilder::default().with_inner_size([1210.,745.])
            .with_min_inner_size([900.,620.]).with_icon(icon.clone()),
        renderer:eframe::Renderer::Wgpu,
        ..Default::default()
    };
    options.wgpu_options.desired_maximum_frame_latency=Some(1);
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup)=&mut options.wgpu_options.wgpu_setup{
        let original=setup.device_descriptor.clone();
        setup.device_descriptor=std::sync::Arc::new(move|a|{
            let mut desc=original(a);
            desc.memory_hints=wgpu::MemoryHints::MemoryUsage;
            desc
        });
    }
    let result=eframe::run_native("LAN Webcam",options,Box::new(move|cc|{
        Ok(Box::new(desktop::App::new(cc,runtime,icon)))
    }));
    result.map_err(|e|anyhow::anyhow!("{e}"))
}
#[path="../direct/preview.rs"] mod preview;
#[cfg(test)]
#[path="../direct/tests.rs"] mod tests;
