fn main() {
    #[cfg(windows)]
    {
        let icon = std::path::Path::new("assets/icon.ico");
        if icon.exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            let _ = res.compile();
        }
    }
}
