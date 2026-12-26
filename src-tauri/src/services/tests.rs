//! Synthetic evidence checks spanning the service boundaries and IPC payloads.
use super::{acquisition::verify, export, hashing::source};
use std::{cell::RefCell, fs, sync::atomic::AtomicBool};

const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

#[test]
fn source_hash_and_verified_export_preserve_bytes_and_progress() {
    let root = tempfile::tempdir().unwrap();
    let original = root.path().join("original.bin");
    fs::write(&original, b"abc").unwrap();
    let path = original.to_str().unwrap().to_string();
    let request: crate::commands::HashSourceInput =
        serde_json::from_value(serde_json::json!({"path": path, "containerType": "disk"})).unwrap();
    let algorithm = source::validate_hash_source_request(&request, "sha-256").unwrap();
    let mut last_progress = None;
    let hash = source::hash_source(request, algorithm, |event| {
        last_progress = Some(serde_json::to_value(event).unwrap());
    })
    .unwrap();
    assert_eq!(hash.hash, ABC_SHA256);
    assert_eq!(hash.bytes_hashed, 3);
    let progress = last_progress.unwrap();
    assert_eq!(progress["sourceId"], hash.source_id);
    assert_eq!(progress["current"], 3);
    assert_eq!(progress["percent"], 100.0);

    let output = root.path().join("copy");
    let events = RefCell::new(Vec::new());
    let options: crate::commands::CopyOptions = serde_json::from_value(serde_json::json!({
        "computeHashes": true,
        "verifyAfterCopy": true,
        "generateJsonManifest": true
    }))
    .unwrap();
    let report = export::export_files(
        vec![path],
        output.to_str().unwrap().into(),
        Some(options),
        |event| {
            events
                .borrow_mut()
                .push(serde_json::to_value(event).unwrap())
        },
    )
    .unwrap();
    assert_eq!(
        (
            report.files_copied,
            report.files_failed,
            report.bytes_copied
        ),
        (1, 0, 3)
    );
    let events = events.into_inner();
    assert_eq!(events.first().unwrap()["phase"], "calculating");
    assert_eq!(events.last().unwrap()["phase"], "complete");
    assert!(events
        .iter()
        .all(|event| event["operationId"] == report.operation_id));
    assert!(!export::cancel_export(report.operation_id).unwrap());
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(report.json_manifest_path.unwrap()).unwrap()).unwrap();
    assert_eq!(manifest["files"][0]["sha256"], ABC_SHA256);
    assert_eq!(manifest["files"][0]["copyVerified"], true);
    assert_eq!(fs::read(output.join("original.bin")).unwrap(), b"abc");
    assert_eq!(fs::read(original).unwrap(), b"abc");
}

#[test]
fn ordered_raw_readback_checks_digest_size_and_cancellation() {
    let root = tempfile::tempdir().unwrap();
    let mut segments = [root.path().join("image.dd"), root.path().join("image.002")];
    fs::write(&segments[0], b"a").unwrap();
    fs::write(&segments[1], b"bc").unwrap();
    let check = |paths: &[std::path::PathBuf], size, cancel| {
        verify::verify_raw(paths, size, ABC_SHA256, &AtomicBool::new(cancel), |_| {})
    };
    check(&segments, 3, false).unwrap();
    assert!(check(&segments, 2, false).unwrap_err().contains("exceeds"));
    assert!(check(&segments, 4, false).unwrap_err().contains("Expected"));
    assert!(check(&segments, 3, true).unwrap_err().contains("cancelled"));
    segments.swap(0, 1);
    assert!(check(&segments, 3, false).unwrap_err().contains("mismatch"));
}
