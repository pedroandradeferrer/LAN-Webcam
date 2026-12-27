fn main(){
    println!("cargo:rerun-if-changed=src/direct/dxva.cpp");
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap()=="windows" {
        cc::Build::new().cpp(true).flag("/std:c++17").flag("/EHsc")
            .file("src/direct/dxva.cpp").compile("dxva");
        for lib in ["d3d11","dxgi","dxguid","mfplat","mfuuid","wmcodecdspuuid","ole32"]{
            println!("cargo:rustc-link-lib={lib}");
        }
    }
}
