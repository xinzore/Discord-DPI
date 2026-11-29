fn main() {
    println!("cargo:rerun-if-changed=assets/discord-dpi.ico");
    println!("cargo:rerun-if-changed=assets/windows.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/discord-dpi.ico")
            .set_manifest_file("assets/windows.manifest")
            .set("FileDescription", "Discord DPI")
            .set("ProductName", "Discord DPI")
            .set("OriginalFilename", "discord-dpi.exe");
        resource
            .compile()
            .expect("Windows simgesi ve sürüm kaynakları derlenemedi.");
    }
}
