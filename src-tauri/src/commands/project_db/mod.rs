// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Tauri commands for per-project SQLite database (.ffxdb) operations.
//!
//! These commands operate on the currently-open project database.
//! The database is opened/created when a project is loaded, and closed
//! when the project is closed.

mod activity;
mod artifacts;
mod bookmarks;
mod collections;
mod evidence;
mod forensic;
#[cfg(test)]
mod isolation_tests;
mod processed;
mod search;
mod source_analysis;
mod utilities;
mod workflow;

pub use activity::*;
pub use artifacts::*;
pub use bookmarks::*;
pub use collections::*;
pub use evidence::*;
pub use forensic::*;
pub use processed::*;
pub use search::*;
pub use source_analysis::*;
pub use utilities::*;
pub use workflow::*;

use crate::project_db::ProjectDatabase;
use crate::storage::sessions::{self, OpeningWindow, ProjectOwner};
pub(crate) use crate::storage::sessions::{with_project_db, with_project_db_result};
use tracing::{info, warn};

// =============================================================================
// Lifecycle Commands
// =============================================================================

/// Open or create a project database for a .cffx project file.
/// If the .ffxdb doesn't exist, it will be created and data migrated from the .cffx.
///
/// The database is associated with the calling window's label so each window
/// can have its own project open independently.
#[tauri::command]
pub async fn project_db_open(
    window: tauri::Window,
    cffx_path: String,
    expected_project_id: Option<String>,
    expected_saved_at: Option<String>,
    expected_generation: Option<String>,
) -> Result<String, String> {
    let opening = OpeningWindow::begin(window.label())?;
    tauri::async_runtime::spawn_blocking(move || {
        open_checked(
            opening,
            cffx_path,
            expected_project_id,
            expected_saved_at,
            expected_generation,
        )
    })
    .await
    .map_err(|e| format!("Project DB open task failed: {}", e))?
}

#[cfg(test)]
fn project_db_open_blocking(opening: OpeningWindow, cffx_path: String) -> Result<String, String> {
    open_checked(opening, cffx_path, None, None, None)
}

fn open_checked(
    opening: OpeningWindow,
    cffx_path: String,
    expected_project_id: Option<String>,
    expected_saved_at: Option<String>,
    expected_generation: Option<String>,
) -> Result<String, String> {
    sessions::open_checked(
        opening,
        cffx_path,
        expected_project_id,
        expected_saved_at,
        expected_generation,
        recover_pending_work,
    )
}

fn recover_pending_work(db: &ProjectDatabase) -> Result<(), String> {
    // Reconcile outstanding work before exposing this handle to commands.
    crate::commands::vfs::export_audit::recover(db)
        .map_err(|e| format!("Failed to reconcile interrupted NTFS exports: {e}"))?;
    #[cfg(feature = "flavor-review")]
    crate::report::commands::recover_pending_reports(db)?;
    #[cfg(feature = "flavor-review")]
    crate::search::export_history::recover(db)?;

    Ok(())
}

/// Close the project database for the calling window.
/// Performs a WAL checkpoint before closing to ensure all data is flushed
/// to the main database file (prevents data-only-in-WAL on external volumes).
#[tauri::command]
pub async fn project_db_close(window: tauri::Window) -> Result<(), String> {
    let label = window.label().to_string();
    // Detach before scheduling the checkpoint. A queued close must never
    // remove a new database that subsequently reused this window label.
    let db = take_window_project(&label);
    tauri::async_runtime::spawn_blocking(move || project_db_close_blocking(label, db))
        .await
        .map_err(|e| format!("Project DB close task failed: {}", e))?
}

fn take_window_project(label: &str) -> Option<ProjectDatabase> {
    let (db, last_project) = OpeningWindow::detach(label);
    // The reader pools are shared across windows. Leave other projects' caches intact.
    if last_project {
        super::vfs::clear_image_readers();
    }
    db
}

fn project_db_close_blocking(label: String, db: Option<ProjectDatabase>) -> Result<(), String> {
    if let Some(db) = db {
        // Checkpoint WAL before closing — best-effort, don't fail the close
        match db.wal_checkpoint() {
            Ok((log_size, frames)) => {
                info!(
                    "WAL checkpoint on close: {} log pages, {} frames checkpointed",
                    log_size, frames
                );
            }
            Err(e) => {
                warn!("WAL checkpoint on close failed (non-fatal): {}", e);
            }
        }
        info!(window = %label, "Project DB closed");
    }
    Ok(())
}

/// Check if the calling window has a project database open.
#[tauri::command]
pub fn project_db_is_open(window: tauri::Window) -> bool {
    sessions::is_open(window.label())
}

/// Get the file path of the calling window's project database.
#[tauri::command]
pub fn project_db_path(window: tauri::Window) -> Result<String, String> {
    with_project_db(window.label(), |db| {
        Ok(db.path().to_string_lossy().to_string())
    })
}

/// Get project database statistics for the calling window.
#[tauri::command]
pub async fn project_db_get_stats(
    window: tauri::Window,
) -> Result<crate::project_db::ProjectDbStats, String> {
    let owner = ProjectOwner::capture(window.label())?;
    tauri::async_runtime::spawn_blocking(move || owner.with(|db| db.get_stats()))
        .await
        .map_err(|e| format!("Project DB stats task failed: {}", e))?
}

// =============================================================================
// Window Lifecycle Cleanup
// =============================================================================

/// Clean up the project database for a destroyed window.
///
/// Called from `common_window_event` in `app/bootstrap.rs` on window destruction.
/// This is a safety net — normally the frontend calls `project_db_close`
/// before the window closes, but if the window is force-closed or crashes,
/// this ensures the database connection is dropped and WAL is checkpointed.
pub fn cleanup_window_project_db(label: &str) {
    if let Some(db) = take_window_project(label) {
        match db.wal_checkpoint() {
            Ok((log_size, frames)) => {
                info!(
                    "WAL checkpoint on window destroy: {} log pages, {} frames checkpointed",
                    log_size, frames
                );
            }
            Err(e) => {
                warn!("WAL checkpoint on window destroy failed (non-fatal): {}", e);
            }
        }
        info!(window = %label, "Project DB cleaned up on window destroy");
    }
}

#[cfg(test)]
mod tests {
    use super::take_window_project;

    #[test]
    fn project_close_cancels_only_its_own_active_hash_batch() {
        use crate::services::hashing::queue as hash_queue;
        use std::sync::atomic::Ordering;
        let label = "project-close-active-verify";
        let active = hash_queue::begin(label).unwrap();
        let other = hash_queue::begin("project-close-other-verify").unwrap();
        hash_queue::set_paused(label, true).unwrap();
        drop(take_window_project(label));
        assert!(active.stopped() && !active.paused() && active.closing.load(Ordering::Acquire));
        assert!(!other.stopped() && !other.closing.load(Ordering::Acquire));
        drop(active);
        let next = hash_queue::begin(label).unwrap();
        assert!(!next.stopped() && !next.closing.load(Ordering::Acquire));
    }
}
