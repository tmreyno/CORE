// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Pair a supplied digest with the active window's history before I/O.

pub use crate::services::acquisition::manifest::Receipt;
use crate::services::acquisition::manifest::{check, SUFFIX};
use crate::storage::sessions::manifest_pins;

#[tauri::command]
pub async fn recheck_acquisition_manifest(
    window: tauri::Window,
    path: String,
    expected_sha256: String,
) -> Result<Receipt, String> {
    let base = path
        .strip_suffix(SUFFIX)
        .ok_or("Select a .core-manifest.json file")?
        .to_owned();
    let mut pins = manifest_pins(window.label())?;
    let recorded = pins.remove(&path);
    let expected = if expected_sha256.is_empty() {
        recorded.ok_or("No matching project record. Enter the SHA-256 from a separately preserved acquisition record.")?
    } else {
        if recorded.is_some_and(|pin| !pin.eq_ignore_ascii_case(&expected_sha256)) {
            return Err("Supplied digest conflicts with the project history".into());
        }
        expected_sha256
    };
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("A trusted SHA-256 digest is required".into());
    }
    tauri::async_runtime::spawn_blocking(move || check(&base, Some(&expected)))
        .await
        .map_err(|e| e.to_string())?
}
