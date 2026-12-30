fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app_icon.ico");
        res.set("ProductName", "Welington IPTV Player");
        res.set("FileDescription", "Welington IPTV Player — Windows Portable (Rust + libmpv)");
        res.set("LegalCopyright", "Welington IPTV Player");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Falha ao embutir recurso Windows (.ico): {e}");
        }
    }
}
