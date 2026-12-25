fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "TrayDisplayControl");
        res.set("FileDescription", "DDC/CI Display & Night Shift Tray Control");
        res.set("LegalCopyright", "Santiago Riano");
        let _ = res.compile();
    }
}
