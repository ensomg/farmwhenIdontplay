fn main() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/app.ico");
    res.set("ProductName", "farmwhenIdontplay");
    let _ = res.compile();
}
