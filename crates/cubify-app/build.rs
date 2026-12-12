fn main() {
    println!("cargo:rerun-if-changed=assets/icon/cubify.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon/cubify.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not add the icon to cubify.exe: {e}");
        }
    }
}
