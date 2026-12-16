fn main() {
    println!("cargo:rerun-if-changed=assets/satofre.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/satofre.ico");
        let ver_str = env!("CARGO_PKG_VERSION");
        let parts: Vec<u64> = ver_str.split('.').map(|s| s.parse().unwrap_or(0)).collect();
        let ver = (parts.first().copied().unwrap_or(0) << 48)
            | (parts.get(1).copied().unwrap_or(0) << 32)
            | (parts.get(2).copied().unwrap_or(0) << 16);
        res.set_version_info(winresource::VersionInfo::FILEVERSION, ver);
        res.set_version_info(winresource::VersionInfo::PRODUCTVERSION, ver);
        res.set("ProductName", "satofre");
        res.set("FileDescription", "satofre - financas pessoais em sats (TUI local, offline)");
        res.set("CompanyName", "satofre (open source, MIT)");
        res.set("LegalCopyright", "MIT License - https://github.com/berntau/satofre");
        res.set("OriginalFilename", "satofre.exe");
        res.set("InternalName", "satofre");
        res.set("ProductVersion", ver_str);
        res.set("FileVersion", ver_str);
        res.set("Comments", "https://github.com/berntau/satofre");
        if let Err(e) = res.compile() {
            eprintln!("aviso: não foi possível embutir os recursos do Windows: {e}");
        }
    }
}
