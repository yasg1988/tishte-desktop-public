use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets/tishte.ico");
    println!("cargo:rerun-if-changed=assets/icon.rc");
    let res = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.res");
    let version = env!("CARGO_PKG_VERSION");
    let numbers = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    let rc = res.with_extension("rc");
    let template = std::fs::read_to_string("assets/icon.rc").unwrap();
    std::fs::write(
        &rc,
        template
            .replace("@VERSION@", version)
            .replace("@NUMBERS@", &numbers),
    )
    .unwrap();
    let status = Command::new("rc.exe")
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg(&rc)
        .status()
        .expect("Windows SDK rc.exe required");
    assert!(status.success(), "Unable to compile icon resource");
    println!("cargo:rustc-link-arg={}", res.display());
}
