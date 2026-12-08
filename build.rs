fn main() {
    println!("cargo:rustc-link-arg=/SUBSYSTEM:WINDOWS");
    println!("cargo:rerun-if-changed=icon.ico");

    let mut res = std::fs::File::create("app.rc").expect("failed to create app.rc");
    use std::io::Write;
    writeln!(res, "1 ICON \"icon.ico\"").expect("failed to write app.rc");

    let status = std::process::Command::new("rc.exe")
        .args(["/nologo", "app.rc"])
        .status();

    if let Ok(st) = status {
        if st.success() {
            println!("cargo:rustc-link-arg=app.res");
        }
    }
}
