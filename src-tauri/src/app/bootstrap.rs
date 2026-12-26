// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Shared setup, per-window cleanup and desktop process lifetime.

#[cfg(feature = "flavor-review")]
use crate::search;
use crate::{archive, commands, database, menu, ufed};
use tracing::info;

/// Common setup logic shared by all build flavors.
///
/// Returns immediately — all initialization is deferred to a background thread
/// so the window appears as fast as possible. By the time the frontend JS bundle
/// loads and the user can interact, the deferred init will have completed.
pub(super) fn common_setup(
    app: &mut tauri::App,
    run_start: std::time::Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    info!(
        elapsed_ms = run_start.elapsed().as_millis(),
        "setup() callback"
    );

    let app_handle = app.handle().clone();
    std::thread::spawn(move || {
        deferred_init(app_handle, run_start);
    });

    info!(
        elapsed_ms = run_start.elapsed().as_millis(),
        "setup() complete — deferred init spawned"
    );
    Ok(())
}

/// Run all initialization work in background after the window is visible.
fn deferred_init(app_handle: tauri::AppHandle, run_start: std::time::Instant) {
    // Pre-warm rayon thread pool (first use is slow)
    let rayon_start = std::time::Instant::now();
    let _: Vec<_> = (0..rayon::current_num_threads()).collect();
    rayon::scope(|_| {});
    info!(
        elapsed_ms = rayon_start.elapsed().as_millis(),
        threads = rayon::current_num_threads(),
        "Rayon thread pool warmed"
    );

    // Initialize system stats in background (expensive sysinfo refresh — spawns its own thread)
    commands::system::init_system_stats_background();

    // Detect portable mode (must complete before database init — determines DB path)
    commands::portable::init_portable_mode();

    // Clean stale preview/temp artifacts once per backend process start.
    // This avoids frontend reload/HMR teardown repeatedly invoking cache cleanup.
    let _ = commands::system::cleanup_preview_cache_blocking();

    // Register archive operations bridge for UFED ZIP container support
    ufed::init_archive_bridge();

    // Register UFED detection bridge for archive::info() UFED-in-ZIP detection
    archive::init_archive_ufed_bridge();

    // Initialize database (after portable mode is resolved)
    let db_start = std::time::Instant::now();
    let _ = database::get_db();
    info!(
        elapsed_ms = db_start.elapsed().as_millis(),
        "Database initialized"
    );

    // Start background system stats monitoring
    commands::system::start_system_stats_monitor(app_handle);

    info!(
        elapsed_ms = run_start.elapsed().as_millis(),
        "Deferred init complete"
    );
}

/// Common window event handler shared by all build flavors.
pub(super) fn common_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if let tauri::WindowEvent::Focused(true) = event {
        let _ = menu::refresh_project_menu(window);
    }
    if let tauri::WindowEvent::Destroyed = event {
        menu::forget_window(window.label());
        #[cfg(feature = "flavor-review")]
        search::remove_search_index(window.label());
        // Project cleanup cancels both pending and active hash work for this window.
        commands::project_db::cleanup_window_project_db(window.label());
    }
}

/// Common run event handler shared by all build flavors (macOS keep-alive).
pub(super) fn common_run_event(_app_handle: &tauri::AppHandle, event: tauri::RunEvent) {
    match event {
        tauri::RunEvent::ExitRequested { api, .. } => {
            api.prevent_exit();
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen {
            has_visible_windows,
            ..
        } if !has_visible_windows => {
            if let Err(e) = crate::menu::create_new_window_from_app(_app_handle) {
                eprintln!("Failed to create window on reopen: {e}");
            }
        }
        _ => {}
    }
}
