fn main() {
    println!("cargo:rerun-if-changed=assets/satofre.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/satofre.ico");
        if let Err(e) = res.compile() {
            eprintln!("aviso: não foi possível embutir o ícone: {e}");
        }
    }
}
