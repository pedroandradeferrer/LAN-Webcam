fn main(){
    println!("cargo:rerun-if-changed=src/direct/dxva.cpp");
    println!("cargo:rerun-if-changed=src/direct/amd.hpp");
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap()=="windows" {
        println!("cargo:rerun-if-changed=src/direct/mask.cpp");
        winresource::WindowsResource::new().set_icon("../native/assets/icon.ico").compile().unwrap();
        cc::Build::new().cpp(true).flag("/std:c++20").flag("/EHsc").flag("/bigobj")
            .file("src/direct/mask.cpp").compile("mask");
        cc::Build::new().cpp(true).flag("/std:c++17").flag("/EHsc")
            .include("../amf-sdk/amf/public/include")
            .file("src/direct/dxva.cpp").compile("dxva");
        for lib in ["d3d11","windowsapp","dxgi","dxguid","mfplat","mfuuid","wmcodecdspuuid","ole32"]{
            println!("cargo:rustc-link-lib={lib}");
        }
    }
}
