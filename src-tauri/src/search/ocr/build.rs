//! Build the Vision bridge with the same macOS SDK as the desktop app.
//! No external OCR executable, language data, or runtime download is needed.
use std::{env, path::PathBuf, process::Command};

pub fn build() {
    println!("cargo:rustc-check-cfg=cfg(core_macos_ocr)");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos")
        || env::var_os("CARGO_FEATURE_FLAVOR_REVIEW").is_none()
    {
        return;
    }
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        _ => return,
    };
    let src = "src/search/ocr/vision.m";
    println!("cargo:rerun-if-changed={src}");
    println!("cargo:rerun-if-changed=src/search/ocr/build.rs");
    println!("cargo:rerun-if-env-changed=SDKROOT");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let object = out.join("vision.o");
    let archive = out.join("libcore_ocr.a");
    let compile = Command::new("xcrun")
        .args([
            "clang",
            "-arch",
            arch,
            "-O2",
            "-fobjc-arc",
            "-fblocks",
            "-c",
            src,
            "-o",
        ])
        .arg(&object)
        .status()
        .expect("Run macOS compiler for the Vision OCR bridge");
    assert!(compile.success(), "Unable to compile the Vision OCR bridge");
    let pack = Command::new("xcrun")
        .args(["libtool", "-static", "-o"])
        .arg(archive)
        .arg(object)
        .status()
        .expect("Archive the Vision OCR bridge");
    assert!(pack.success(), "Unable to archive the Vision OCR bridge");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=core_ocr");
    // Clang lowers @available to a compiler-rt call for deployment targets
    // before macOS 10.15. Rust's final link omits Clang's default libraries.
    // Use the same Xcode toolchain as the bridge and pull only needed objects.
    let runtime = Command::new("xcrun")
        .args(["clang", "-arch", arch, "-print-file-name=libclang_rt.osx.a"])
        .output()
        .expect("Locate the macOS Clang runtime");
    let library = PathBuf::from(
        String::from_utf8(runtime.stdout)
            .expect("Clang runtime path")
            .trim(),
    );
    assert!(
        runtime.status.success() && library.is_file(),
        "Missing macOS Clang runtime"
    );
    println!(
        "cargo:rustc-link-search=native={}",
        library.parent().unwrap().display()
    );
    println!("cargo:rustc-link-lib=static:-bundle=clang_rt.osx");
    println!("cargo:rustc-link-lib=objc");
    for framework in ["Foundation", "Vision", "ImageIO", "CoreGraphics"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
    println!("cargo:rustc-cfg=core_macos_ocr");
}
