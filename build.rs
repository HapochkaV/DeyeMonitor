fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets/DeyeMonitor.ico");
    println!("cargo:rerun-if-changed=assets/windows.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_manifest_file("assets/windows.manifest")
            .set_icon_with_id("assets/DeyeMonitor.ico", "1")
            .set("FileDescription", "DeyeMonitor")
            .set("ProductName", "DeyeMonitor")
            .set("OriginalFilename", "DeyeMonitor.exe")
            .compile()?;
    }
    Ok(())
}
