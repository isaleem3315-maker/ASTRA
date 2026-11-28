fn main() {
    #[cfg(windows)]
    {
        let mut r = winres::WindowsResource::new();
        r.set_icon("assets/astra.ico");
        r.set("ProductName", "Astra");
        r.set("FileDescription", "Astra Browser");
        r.compile().unwrap();
    }
}
