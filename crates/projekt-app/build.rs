//! Embeds the application icon and the version information in `projekt.exe` (Windows resource).
//! Cross-compiling from Linux uses `x86_64-w64-mingw32-windres` (mingw-w64).

fn main() {
    println!("cargo:rerun-if-changed=assets/icons/projekt.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icons/projekt.ico");
    res.set("ProductName", "Projekt");
    res.set("FileDescription", "Projekt - live visuals and video mapping");
    res.set("InternalName", "projekt");
    res.set("OriginalFilename", "projekt.exe");
    // FileVersion and ProductVersion come from CARGO_PKG_VERSION (the workspace version).
    if let Err(e) = res.compile() {
        panic!("cannot embed the Windows resource: {e}");
    }
}
