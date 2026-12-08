use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rustc-link-arg=/SUBSYSTEM:WINDOWS");
    println!("cargo:rerun-if-changed=icon.ico");

    if Path::new("icon.ico").exists() {
        if let Ok(mut res) = File::create("app.rc") {
            let _ = writeln!(res, "1 ICON \"icon.ico\"");
        }
        if let Ok(status) = Command::new("rc.exe").args(["/nologo", "app.rc"]).status() {
            if status.success() {
                println!("cargo:rustc-link-arg=app.res");
            }
        }
    }
}
