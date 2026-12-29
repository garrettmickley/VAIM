use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => {
            println!("cargo:rerun-if-changed=src/macos_windows.m");
            cc::Build::new()
                .file("src/macos_windows.m")
                .flag("-fobjc-arc")
                .compile("vaim_windows");
            return;
        }
        Ok("windows") => {}
        _ => return,
    }

    let assets = "src/assets/app-icon";
    println!("cargo:rerun-if-changed={assets}/vaim.rc");
    println!("cargo:rerun-if-changed={assets}/vaim.ico");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    let (mut compiler, resource) = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let target = env::var("TARGET").expect("Cargo target triple");
        let resource = out_dir.join("vaim-icon.res");
        let mut rc =
            find_msvc_tools::find(&target, "rc.exe").unwrap_or_else(|| Command::new("rc.exe"));
        rc.arg("/nologo").arg("/fo").arg(&resource).arg("vaim.rc");
        (rc, resource)
    } else {
        let arch = env::var("CARGO_CFG_TARGET_ARCH").expect("Windows target architecture");
        let prefix = if arch == "x86" { "i686" } else { &arch };
        let resource = out_dir.join("vaim-icon.o");
        let mut windres = Command::new(format!("{prefix}-w64-mingw32-windres"));
        windres
            .args(["-i", "vaim.rc", "-O", "coff", "-o"])
            .arg(&resource);
        (windres, resource)
    };

    let status = compiler
        .current_dir(assets)
        .status()
        .expect("could not run the Windows resource compiler for the VAIM icon");
    assert!(
        status.success(),
        "Windows resource compiler failed: {status}"
    );
    println!("cargo:rustc-link-arg-bin=vaim={}", resource.display());
}
