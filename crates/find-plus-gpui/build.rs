fn main() {
    #[cfg(windows)]
    {
        let mut resource = winres::WindowsResource::new();
        resource.set_icon("assets/find-plus.ico");
        resource.set("FileDescription", "find+ local file search");
        resource.set("ProductName", "find+");
        resource.set("OriginalFilename", "find-plus.exe");
        resource
            .compile()
            .expect("failed to compile Windows application resources");
    }
}
