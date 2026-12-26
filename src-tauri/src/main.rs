// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(feature = "flavor-review")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--evidence-report")) {
        if let Err(error) =
            ffx_check_lib::report::integrity::command(&std::env::args().skip(2).collect::<Vec<_>>())
        {
            eprintln!("Evidence report failed: {error}");
            std::process::exit(1);
        }
        return;
    }

    #[cfg(feature = "mod-viewers")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--evidence-recovery")) {
        if let Err(error) =
            ffx_ewf::recovery::command(&std::env::args().skip(2).collect::<Vec<_>>())
        {
            eprintln!("Evidence recovery failed: {error}");
            std::process::exit(1);
        }
        return;
    }

    #[cfg(feature = "mod-viewers")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--evidence-timeline")) {
        let args = std::env::args().skip(2).collect::<Vec<_>>();
        if let Err(error) = ffx_check_lib::commands::project_db::timeline::command(&args) {
            eprintln!("Evidence timeline failed: {error}");
            std::process::exit(1);
        }
        return;
    }

    // Initialize logging/tracing system
    // Control log level with RUST_LOG env var:
    //   RUST_LOG=debug ./ffx-check
    //   RUST_LOG=ffx_check_lib::ewf=trace ./ffx-check
    ffx_check_lib::logging::init();

    ffx_check_lib::run()
}
