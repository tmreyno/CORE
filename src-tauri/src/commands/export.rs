// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Desktop progress notifications and cancellation for verified exports.

use crate::services::export;
pub use crate::services::export::{CopyOptions, CopyProgress, CopyResult, ExportMetadata};
use tauri::{Emitter, Window};

/// Export/copy files to a destination directory with optional forensic features
///
/// Unified command that supports:
/// - Simple copy (when compute_hashes = false)
/// - Forensic export with hashing and manifests (when compute_hashes = true)
/// - Hash verification against known values
/// - JSON and TXT report generation
///
/// # Arguments
/// * `source_paths` - Array of file/directory paths to export
/// * `destination` - Destination directory
/// * `options` - Export options controlling hashing, verification, and reports
/// * `window` - Tauri window for progress events
///
/// # Returns
/// * `Ok(CopyResult)` - Export completed (may have partial failures)
/// * `Err(message)` - Fatal error
#[tauri::command]
pub async fn export_files(
    source_paths: Vec<String>,
    destination: String,
    options: Option<CopyOptions>,
    window: Window,
) -> Result<CopyResult, String> {
    export::export_files(source_paths, destination, options, |progress| {
        let _ = window.emit("copy-progress", progress);
    })
}

/// Cancel an in-progress export operation
#[tauri::command]
pub async fn cancel_export(operation_id: String) -> Result<bool, String> {
    export::cancel_export(operation_id)
}
