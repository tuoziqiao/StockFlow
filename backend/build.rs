fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=migrations");
    println!("cargo:rerun-if-changed=../frontend/dist");
    let html = std::fs::read_to_string("../frontend/dist/index.html")?;
    if !html.contains("/assets/") {
        return Err(std::io::Error::other("请先运行 npm run build"));
    }
    println!("cargo:rerun-if-changed=jht.ico");
    winresource::WindowsResource::new()
        .set_icon("jht.ico")
        .compile()
}
