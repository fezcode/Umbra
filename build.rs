//! Embeds the logo as the icon of the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/umbra.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/umbra.ico");
        if let Err(e) = resource.compile() {
            println!("cargo:warning=building without an executable icon: {e}");
        }
    }
}
