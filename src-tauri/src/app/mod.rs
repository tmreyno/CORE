// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Keep command registration explicit for each edition. All editions
//! install the same plugins before registering menus and commands.

mod acquire;
mod bootstrap;
#[cfg(feature = "flavor-review")]
mod full;
pub mod menu;

pub use acquire::run_acquire;
#[cfg(feature = "flavor-review")]
pub(crate) use full::run_full;

fn builder() -> tauri::Builder<tauri::Wry> {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
}
