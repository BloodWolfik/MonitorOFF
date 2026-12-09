fn main() {
    println!("cargo:rerun-if-changed=assets/monitor.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/monitor.ico")
        .compile()
        .expect("could not embed the application icon");
}
