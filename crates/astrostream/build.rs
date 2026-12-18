fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "AstroStream");
        res.set(
            "FileDescription",
            "AstroStream — free streaming & recording studio",
        );
        if let Err(e) = res.compile() {
            println!("cargo:warning=icon resource: {e}");
        }
    }
    println!("cargo:rerun-if-changed=assets/icon.ico");
}
