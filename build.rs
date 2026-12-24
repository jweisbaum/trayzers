use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=packaging/Trayzers.rc");
    println!("cargo:rerun-if-changed=packaging/Trayzers.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }

    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    let compiler = find_msvc_tools::find_windows_sdk(&arch)
        .and_then(|sdk| sdk.path().map(|p| p.join("rc.exe")).find(|p| p.is_file()))
        .unwrap_or_else(|| {
            if cfg!(windows) {
                "rc.exe".into()
            } else {
                "llvm-rc".into()
            }
        });
    let resource = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("Trayzers.res");
    let result = Command::new(compiler)
        .args(["/nologo", "/fo"])
        .arg(&resource)
        .arg("packaging/Trayzers.rc")
        .status()
        .expect("The Windows SDK resource compiler is required to embed the Trayzers icon");
    assert!(result.success(), "Could not compile the Trayzers resources");
    println!("cargo:rustc-link-arg-bins={}", resource.display());
}
