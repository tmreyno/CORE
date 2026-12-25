// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================
//
// libewf-ffi build script
//
// Discovery order:
//   1. LIBEWF_DIR env var → link directly
//   2. Patched bundled static library for supported targets
//   3. pkg-config → system-installed libewf (Homebrew, apt, etc.)
//   4. Common library paths (/opt/homebrew/lib, /usr/local/lib)
//   5. Stub fallback → compiles stub.c providing all FFI symbols
//      (EWF C-library features return errors at runtime; pure-Rust
//       EWF reader and L01 writer are unaffected)

fn main() {
    println!("cargo:rerun-if-changed=src/stub.c");
    println!("cargo:rerun-if-env-changed=LIBEWF_DIR");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");

    let target = std::env::var("TARGET").unwrap_or_default();
    let host = std::env::var("HOST").unwrap_or_default();
    let is_cross = target != host;
    let is_windows_target = target.contains("windows");
    let is_macos_target = target.contains("apple");

    // --- Step 1: Explicit LIBEWF_DIR ---
    if let Ok(libewf_dir) = std::env::var("LIBEWF_DIR") {
        println!("cargo:warning=Using LIBEWF_DIR={}", libewf_dir);
        println!("cargo:rustc-link-search=native={}", libewf_dir);
        if is_windows_target {
            // On Windows, always link ewf as static (merged .lib from prebuild)
            println!("cargo:rustc-link-lib=static=ewf");
        } else {
            println!("cargo:rustc-link-lib=ewf");
        }
        link_system_deps_for_target(&target);
        return;
    }

    // Stock libewf can misread BZIP2 device information. Use only an exact
    // target match so a host installation cannot shadow the patched archive.
    let bundled = match target.as_str() {
        "aarch64-apple-darwin" => Some(("macos-arm64", "libewf.a")),
        "x86_64-unknown-linux-gnu" => Some(("linux-x64", "libewf.a")),
        "x86_64-pc-windows-msvc" => Some(("windows-x64-msvc", "ewf.lib")),
        _ => None,
    };
    if let Some((platform, name)) = bundled {
        let dir = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap())
            .join("prebuilt")
            .join(platform);
        let archive = dir.join(name);
        println!("cargo:rerun-if-changed={}", archive.display());
        if archive.is_file() {
            println!(
                "cargo:warning=Using bundled libewf at {}",
                archive.display()
            );
            println!("cargo:rustc-link-search=native={}", dir.display());
            println!("cargo:rustc-link-lib=static=ewf");
            link_system_deps_prebuilt(&dir, &target);
            return;
        }
    }

    if !is_cross && pkg_config::Config::new().probe("libewf").is_ok() {
        println!("cargo:warning=Found libewf via pkg-config");
        link_system_deps_for_target(&target);
        return;
    }

    // --- Step 3b: Common library paths (only for native builds) ---
    if !is_cross {
        let search_paths: &[&str] = if is_macos_target {
            &[
                "/opt/homebrew/lib", // Apple Silicon Homebrew
                "/usr/local/lib",    // Intel Homebrew / manual install
            ]
        } else {
            &["/usr/lib", "/usr/local/lib", "/usr/lib/x86_64-linux-gnu"]
        };

        for dir in search_paths {
            let p = std::path::Path::new(dir);
            let has_lib = if is_macos_target {
                p.join("libewf.dylib").exists() || p.join("libewf.a").exists()
            } else if is_windows_target {
                p.join("ewf.lib").exists() || p.join("ewf.dll").exists()
            } else {
                p.join("libewf.so").exists() || p.join("libewf.a").exists()
            };
            if has_lib {
                println!("cargo:warning=Found libewf at: {}", dir);
                println!("cargo:rustc-link-search=native={}", dir);
                println!("cargo:rustc-link-lib=ewf");
                link_system_deps_for_target(&target);
                return;
            }
        }
    }

    // --- Step 4: Stub fallback (all platforms) ---
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let stub_path = std::path::PathBuf::from(&manifest_dir)
        .join("src")
        .join("stub.c");

    if stub_path.exists() {
        println!(
            "cargo:warning=libewf not found — building stub \
             (EWF C-library features disabled; pure-Rust EWF reader \
             and L01 writer still work)"
        );
        cc::Build::new()
            .file(&stub_path)
            .warnings(false)
            .compile("ewf");
    } else {
        println!("cargo:warning=libewf not found and stub.c missing!");
        println!("cargo:rustc-link-lib=ewf");
    }
}

/// Link transitive system dependencies based on TARGET (not host).
fn link_system_deps_for_target(target: &str) {
    if target.contains("apple") || target.contains("linux") {
        println!("cargo:rustc-link-lib=z");
        println!("cargo:rustc-link-lib=bz2");
    } else if target.contains("windows") {
        println!("cargo:rustc-link-lib=zlib");
        println!("cargo:rustc-link-lib=bz2");
        println!("cargo:rustc-link-lib=ws2_32");
        println!("cargo:rustc-link-lib=advapi32");
    }
}

/// Link deps from the prebuilt directory.
fn link_system_deps_prebuilt(prebuilt_dir: &std::path::Path, target: &str) {
    if target.contains("windows") {
        if prebuilt_dir.join("zlib.lib").exists() {
            println!("cargo:rustc-link-lib=zlib");
        }
        if prebuilt_dir.join("bz2.lib").exists() {
            println!("cargo:rustc-link-lib=bz2");
        }
        println!("cargo:rustc-link-lib=ws2_32");
        println!("cargo:rustc-link-lib=advapi32");
    } else {
        link_system_deps_for_target(target);
    }
}
