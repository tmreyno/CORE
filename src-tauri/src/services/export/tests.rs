// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::*;
use tempfile::TempDir;

#[test]
fn staged_copy_preserves_old_data_on_failure() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("existing");
    fs::write(&path, b"original").unwrap();
    for fault in ["read", "cancel", "length", "digest", "collision"] {
        let cancel = AtomicBool::new(false);
        let result = staged_copy(&path, fault != "collision", true, &cancel, |mut f| {
            f.write_all(b"new").unwrap();
            if fault == "read" {
                return Err("injected failure".to_string());
            }
            cancel.store(fault == "cancel", Ordering::Relaxed);
            let hash = if fault == "digest" {
                "bad".to_string()
            } else {
                format!("{:x}", Sha256::digest(b"new"))
            };
            Ok((if fault == "length" { 4 } else { 3 }, Some(hash)))
        });
        assert!(result.is_err(), "{fault}");
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

#[test]
fn duplicate_cancellation_id_cannot_replace_an_active_export() {
    let id = "test-unique-export";
    let flag = register_vfs_export(id).unwrap();
    assert!(register_vfs_export(id).is_err());
    assert!(tauri::async_runtime::block_on(crate::commands::cancel_export(id.into())).unwrap());
    assert!(flag.load(Ordering::Relaxed));
    finish_vfs_export(id);
    assert!(!tauri::async_runtime::block_on(crate::commands::cancel_export(id.into())).unwrap());
}

#[test]
fn required_export_space_saturates_for_huge_totals() {
    assert_eq!(required_export_space(u64::MAX), u64::MAX);
}

#[test]
fn required_export_space_adds_minimum_headroom() {
    assert_eq!(required_export_space(512), 512 + 1024 * 1024);
}

#[test]
fn calculate_total_size_sums_regular_files() {
    let dir = TempDir::new().unwrap();
    let a = dir.path().join("a.bin");
    let b = dir.path().join("b.bin");
    std::fs::write(&a, [0u8; 3]).unwrap();
    std::fs::write(&b, [0u8; 5]).unwrap();

    let paths = vec![
        a.to_string_lossy().to_string(),
        b.to_string_lossy().to_string(),
    ];

    assert_eq!(calculate_total_size(&paths).unwrap(), 8);
}

#[test]
fn calculate_total_size_rejects_missing_source() {
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("missing.bin");
    let paths = vec![missing.to_string_lossy().to_string()];

    let err = calculate_total_size(&paths).unwrap_err();
    assert!(err.contains("Failed to read source metadata"));
}

#[test]
fn collect_files_rejects_missing_source() {
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("missing.bin");
    let paths = vec![missing.to_string_lossy().to_string()];

    let err = collect_files(&paths).unwrap_err();
    assert!(err.contains("Failed to read source metadata"));
}

#[test]
fn collect_files_expands_directory_with_selected_folder_name() {
    let dir = TempDir::new().unwrap();
    let evidence_dir = dir.path().join("Evidence");
    std::fs::create_dir(&evidence_dir).unwrap();
    let file = evidence_dir.join("a.bin");
    std::fs::write(&file, [0u8; 3]).unwrap();
    let paths = vec![evidence_dir.to_string_lossy().to_string()];

    let files = collect_files(&paths).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].1, "Evidence/a.bin");
}

#[test]
fn checked_export_copy_read_len_returns_none_when_file_complete() {
    let source = std::path::Path::new("complete.bin");

    assert_eq!(
        checked_export_copy_read_len(1024, 1024, source).unwrap(),
        None
    );
}

#[test]
fn checked_export_copy_read_len_clamps_to_remaining_tail() {
    let source = std::path::Path::new("tail.bin");

    assert_eq!(
        checked_export_copy_read_len(1024, 1000, source).unwrap(),
        Some(24)
    );
}

#[test]
fn checked_export_copy_read_len_caps_large_remaining_to_buffer_size() {
    let source = std::path::Path::new("large.bin");

    assert_eq!(
        checked_export_copy_read_len(u64::MAX, 0, source).unwrap(),
        Some(COPY_BUFFER_SIZE)
    );
}

#[test]
fn checked_export_copy_read_len_rejects_counter_past_source_size() {
    let source = std::path::Path::new("drifted.bin");
    let err = checked_export_copy_read_len(10, 11, source).unwrap_err();

    assert!(err.contains("exceeded source size"));
}

#[test]
fn checked_export_copy_advance_rejects_overflow() {
    let source = std::path::Path::new("overflow.bin");
    let err = checked_export_copy_advance(u64::MAX, 1, source).unwrap_err();

    assert!(err.contains("overflowed"));
}

#[test]
fn checked_export_copy_advance_adds_bytes_read() {
    let source = std::path::Path::new("advance.bin");

    assert_eq!(checked_export_copy_advance(40, 2, source).unwrap(), 42);
}

#[test]
fn verify_copied_file_accepts_matching_hash() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("copied.bin");
    std::fs::write(&path, b"evidence").unwrap();
    let expected = format!("{:x}", Sha256::digest(b"evidence"));

    assert!(verify_copied_file(&path, &expected).is_ok());
}

#[test]
fn verify_copied_file_rejects_hash_mismatch() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("copied.bin");
    std::fs::write(&path, b"evidence").unwrap();
    let wrong = format!("{:x}", Sha256::digest(b"changed"));

    let err = verify_copied_file(&path, &wrong).unwrap_err();
    assert_eq!(err, "Hash verification failed");
}

#[test]
fn verify_copied_file_preserves_read_error() {
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("missing.bin");
    let expected = format!("{:x}", Sha256::digest(b"evidence"));

    let err = verify_copied_file(&missing, &expected).unwrap_err();
    assert!(err.starts_with("Hash verification error:"));
    assert!(err.contains("Failed to open file for verification"));
}
