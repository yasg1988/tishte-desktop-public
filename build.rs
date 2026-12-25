use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/tishte.ico");
    println!("cargo:rerun-if-changed=assets/icon.rc");
    let res = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.res");
    let status = Command::new("rc.exe")
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg("assets/icon.rc")
        .status()
        .expect("Windows SDK rc.exe required");
    assert!(status.success(), "Unable to compile icon resource");
    println!("cargo:rustc-link-arg={}", res.display());
}
