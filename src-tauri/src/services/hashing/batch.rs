// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Verify each file against a fresh read of its evidence stream.

use super::ewf::verify_ewf_media;
use super::scheduling::is_valid_storage_override_key;
use super::source::{
    is_ad1_type, validate_hash_source_field, MAX_HASH_SOURCE_CONTAINER_TYPE_CHARS,
    MAX_HASH_SOURCE_FIELD_CHARS,
};
use crate::common::HashAlgorithm;
use crate::raw;
use ffx_aff4::Aff4Reader;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::info;

const MAX_BATCH_HASH_FILES: usize = 50_000;
const MAX_BATCH_HASH_OVERRIDE_ENTRIES: usize = 16;
const MAX_BATCH_HASH_CONCURRENCY_OVERRIDE: usize = 128;

#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFileInput {
    pub path: String,
    pub container_type: String,
}

// =============================================================================
// Helper Functions
// =============================================================================

/// Check if a container type string represents an EWF-based format (E01, Ex01, L01, Lx01)
fn is_ewf_type(container_type: &str) -> bool {
    let container_type = container_type.trim().to_lowercase();
    container_type.contains("e01")
        || container_type.contains("encase")
        || container_type.contains("ewf")
        || container_type.contains("ex01")
        || container_type.contains("l01")
        || container_type.contains("lx01")
}

/// Check if a container type string represents an AFF4 format
fn is_aff4_type(container_type: &str) -> bool {
    let container_type = container_type.trim().to_lowercase();
    container_type.contains("aff4") || container_type.contains("aff")
}

/// Verify an AFF4 container by reading the decoded image stream and computing
/// a hash with the user-selected algorithm.  This decompresses bevy data
/// through the AFF4 reader (like EWF verify decompresses chunks), so the
/// resulting hash represents the **original source data**, not the ZIP
/// container bytes.
fn aff4_verify_with_progress(
    path: &str,
    algorithm: &str,
    cancel: &AtomicBool,
    progress_cb: &mut dyn FnMut(u64, u64),
) -> Result<String, String> {
    let mut reader = Aff4Reader::open(path).map_err(|e| format!("Failed to open AFF4: {e}"))?;
    let info = reader.info();
    let stream = match info.streams.as_slice() {
        [stream] => stream,
        [] => return Err("AFF4 container has no image streams".into()),
        streams => {
            return Err(format!(
                "AFF4 contains {} streams. Verify each stream individually.",
                streams.len()
            ))
        }
    };

    let total = stream.size;
    let chunk_size: usize = 1024 * 1024; // 1 MB read chunks
    let mut buf = vec![0u8; chunk_size];
    let mut bytes_read: u64 = 0;

    let mut hasher: crate::common::StreamingHasher = algorithm
        .parse()
        .map_err(|e| format!("Unsupported hash algorithm for AFF4: {e}"))?;
    let use_parallel_updates = algorithm.eq_ignore_ascii_case("blake3");

    progress_cb(0, total);

    while bytes_read < total {
        ensure_batch_open(cancel)?;
        let Some(to_read) = aff4_read_chunk_size(total, bytes_read, chunk_size)? else {
            break;
        };
        let read_buf = &mut buf[..to_read];

        let n = reader
            .read_at(&stream.urn, bytes_read, read_buf)
            .map_err(|e| format!("AFF4 read error at offset {bytes_read}: {e}"))?;
        if n == 0 {
            return Err(format!(
                "AFF4 short read at offset {bytes_read}: expected {total} bytes from stream {}, hashed {bytes_read} bytes",
                stream.urn
            ));
        }

        if use_parallel_updates {
            hasher.update_parallel(&read_buf[..n]);
        } else {
            hasher.update(&read_buf[..n]);
        }

        bytes_read = checked_aff4_bytes_read_advance(bytes_read, n, &stream.urn)?;
        progress_cb(bytes_read, total);
    }

    Ok(hasher.finalize())
}

fn aff4_read_chunk_size(
    total: u64,
    bytes_read: u64,
    chunk_size: usize,
) -> Result<Option<usize>, String> {
    if chunk_size == 0 {
        return Err("AFF4 read chunk size cannot be zero".to_string());
    }

    let remaining = total.checked_sub(bytes_read).ok_or_else(|| {
        format!(
            "AFF4 byte counter exceeded stream size: read {} bytes > expected {} bytes",
            bytes_read, total
        )
    })?;
    if remaining == 0 {
        return Ok(None);
    }

    let chunk_size = u64::try_from(chunk_size)
        .map_err(|_| "AFF4 read chunk size does not fit in u64".to_string())?;
    usize::try_from(remaining.min(chunk_size))
        .map(Some)
        .map_err(|_| "AFF4 read chunk length does not fit in usize".to_string())
}

fn checked_aff4_bytes_read_advance(
    bytes_read: u64,
    chunk_read: usize,
    stream_urn: &str,
) -> Result<u64, String> {
    let chunk_read = u64::try_from(chunk_read)
        .map_err(|_| "AFF4 read byte count does not fit in u64".to_string())?;
    bytes_read.checked_add(chunk_read).ok_or_else(|| {
        format!(
            "AFF4 byte counter overflowed while hashing stream {stream_urn}: read {bytes_read} bytes, next chunk {chunk_read} bytes"
        )
    })
}

pub(crate) fn progress_counter_value(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn ensure_batch_open(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        return Err(super::ewf::CANCELLED.into());
    }
    Ok(())
}

// A path, size and timestamp identify a cache hint, never the bytes that
// are on disk now. Every explicit verification must reread the source.
pub(crate) fn hash_batch_file(
    container_type: &str,
    path: &str,
    algorithm: &str,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<String, String> {
    ensure_batch_open(cancel)?;
    if !is_ewf_type(container_type) {
        crate::services::acquisition::manifest::check_evidence_with_cancel(path, cancel)?;
        ensure_batch_open(cancel)?;
    }

    let hash = if is_ewf_type(container_type) {
        verify_ewf_media(path, algorithm, cancel, &mut progress)?
    } else if is_ad1_type(container_type) {
        ffx_ad1::hash_for_verification(path, algorithm, &mut progress).map_err(|e| e.to_string())?
    } else if is_aff4_type(container_type) {
        aff4_verify_with_progress(path, algorithm, cancel, &mut progress)?
    } else {
        info!(
            path,
            container_type,
            "[HASH-DIAG] Routing to raw::verify_with_progress (archive/raw/unknown)"
        );
        let result = raw::verify_with_progress(path, algorithm, &mut progress);
        info!(
            path,
            success = result.is_ok(),
            "[HASH-DIAG] raw::verify_with_progress returned"
        );
        result.map_err(|e| e.to_string())?
    };

    ensure_batch_open(cancel)?;
    Ok(hash)
}

fn hash_algorithm_worker_name(algorithm: HashAlgorithm) -> &'static str {
    match algorithm {
        HashAlgorithm::Md5 => "md5",
        HashAlgorithm::Sha1 => "sha1",
        HashAlgorithm::Sha256 => "sha256",
        HashAlgorithm::Sha512 => "sha512",
        HashAlgorithm::Blake3 => "blake3",
        HashAlgorithm::Blake2 => "blake2",
        HashAlgorithm::Xxh3 => "xxh3",
        HashAlgorithm::Xxh64 => "xxh64",
        HashAlgorithm::Crc32 => "crc32",
    }
}

pub(crate) fn validate_batch_hash_request(
    files: &[BatchFileInput],
    algorithm: &str,
    concurrency_overrides: Option<HashMap<String, usize>>,
) -> Result<(String, String, HashMap<String, usize>), String> {
    if files.len() > MAX_BATCH_HASH_FILES {
        return Err(format!(
            "Batch hash requested {} files, exceeding limit {}",
            files.len(),
            MAX_BATCH_HASH_FILES
        ));
    }
    for file in files {
        validate_batch_file_input(file)?;
    }

    let algorithm = algorithm
        .parse::<HashAlgorithm>()
        .map_err(|e| e.to_string())?;
    let display_algorithm = algorithm.name().to_string();
    let worker_algorithm = hash_algorithm_worker_name(algorithm).to_string();
    let overrides = validate_batch_hash_overrides(concurrency_overrides.unwrap_or_default())?;

    Ok((display_algorithm, worker_algorithm, overrides))
}

fn validate_batch_file_input(file: &BatchFileInput) -> Result<(), String> {
    validate_hash_source_field(Some(&file.path), "batch path", MAX_HASH_SOURCE_FIELD_CHARS)?;
    validate_hash_source_field(
        Some(&file.container_type),
        "batch containerType",
        MAX_HASH_SOURCE_CONTAINER_TYPE_CHARS,
    )
}

fn validate_batch_hash_overrides(
    overrides: HashMap<String, usize>,
) -> Result<HashMap<String, usize>, String> {
    if overrides.len() > MAX_BATCH_HASH_OVERRIDE_ENTRIES {
        return Err(format!(
            "Batch hash concurrency overrides contain {} entries, exceeding limit {}",
            overrides.len(),
            MAX_BATCH_HASH_OVERRIDE_ENTRIES
        ));
    }

    let mut normalized = HashMap::with_capacity(overrides.len());
    for (key, value) in overrides {
        let normalized_key = key.trim().to_lowercase();
        if normalized_key.is_empty() {
            return Err("Batch hash concurrency override keys cannot be empty".to_string());
        }
        if normalized_key.chars().count() > MAX_HASH_SOURCE_CONTAINER_TYPE_CHARS {
            return Err(format!(
                "Batch hash concurrency override key exceeds limit of {} characters",
                MAX_HASH_SOURCE_CONTAINER_TYPE_CHARS
            ));
        }
        if !is_valid_storage_override_key(&normalized_key) {
            return Err(format!(
                "Unknown batch hash concurrency override key: {normalized_key}"
            ));
        }
        if value > MAX_BATCH_HASH_CONCURRENCY_OVERRIDE {
            return Err(format!(
                "Batch hash concurrency override for {normalized_key} is {value}, exceeding limit {}",
                MAX_BATCH_HASH_CONCURRENCY_OVERRIDE
            ));
        }
        normalized.insert(normalized_key, value);
    }

    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::hash_cache;
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};
    fn batch_file(path: &str, container_type: &str) -> BatchFileInput {
        BatchFileInput {
            path: path.to_string(),
            container_type: container_type.to_string(),
        }
    }

    #[test]
    fn batch_hash_rejects_ambiguous_aff4_streams() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logical.aff4");
        let mut zip = ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, text) in [
            ("container.description", "aff4://volume/"),
            ("version.txt", "major=1\nminor=1\n"),
            ("information.turtle", "<aff4://volume/file1> a aff4:FileImage.\n<aff4://volume/file2> a aff4:FileImage.\n"),
        ] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        drop(zip.finish().unwrap());
        let err = aff4_verify_with_progress(
            path.to_str().unwrap(),
            "sha256",
            &AtomicBool::new(false),
            &mut |_, _| panic!("unexpected progress"),
        )
        .unwrap_err();
        assert!(err.contains("2 streams"), "{err}");
    }

    #[test]
    fn native_ewf_open_failure_reaches_the_caller() {
        if !libewf_ffi::is_available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing.E01");
        let err = verify_ewf_media(
            path.to_str().unwrap(),
            "SHA-256",
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert!(err.contains("libewf open failed"), "{err}");
    }

    #[test]
    fn aff4_read_chunk_size_clamps_to_chunk_size_before_usize_conversion() {
        assert_eq!(
            aff4_read_chunk_size(u64::MAX, 0, 1024 * 1024).unwrap(),
            Some(1024 * 1024)
        );
    }

    #[test]
    fn aff4_read_chunk_size_uses_remaining_tail() {
        assert_eq!(aff4_read_chunk_size(4096, 4000, 1024).unwrap(), Some(96));
    }

    #[test]
    fn aff4_read_chunk_size_returns_none_when_complete() {
        assert_eq!(aff4_read_chunk_size(4096, 4096, 1024).unwrap(), None);
    }

    #[test]
    fn aff4_read_chunk_size_rejects_counter_past_stream_size() {
        let err = aff4_read_chunk_size(4096, 8192, 1024).unwrap_err();

        assert!(err.contains("exceeded stream size"));
    }

    #[test]
    fn aff4_read_chunk_size_rejects_zero_chunk_size() {
        let err = aff4_read_chunk_size(4096, 0, 0).unwrap_err();

        assert!(err.contains("cannot be zero"));
    }

    #[test]
    fn checked_aff4_bytes_read_advance_adds_chunk_size() {
        assert_eq!(
            checked_aff4_bytes_read_advance(40, 2, "aff4://stream").unwrap(),
            42
        );
    }

    #[test]
    fn checked_aff4_bytes_read_advance_rejects_overflow() {
        let err = checked_aff4_bytes_read_advance(u64::MAX, 1, "aff4://stream").unwrap_err();

        assert!(err.contains("overflowed"));
    }

    #[test]
    fn progress_counter_value_preserves_representable_values() {
        assert_eq!(progress_counter_value(42), 42);
    }

    #[test]
    fn progress_counter_value_saturates_large_values() {
        assert_eq!(progress_counter_value(u64::MAX), usize::MAX);
    }

    #[test]
    fn is_ewf_type_matches_extension_and_mime_identifiers() {
        assert!(is_ewf_type("e01"));
        assert!(is_ewf_type("EWF"));
        assert!(is_ewf_type("application/x-ewf"));
        assert!(is_ewf_type("EWF-E01"));
        assert!(is_ewf_type("EnCase (E01)"));
        assert!(is_ewf_type("Lx01"));
        assert!(!is_ewf_type("ad1"));
        assert!(!is_ewf_type("raw"));
    }

    #[test]
    fn batch_reverification_reads_changed_raw_bytes_with_original_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("image.dd");
        std::fs::write(&file, b"abc").unwrap();
        let path = file.to_str().unwrap();
        let verify = || hash_batch_file("raw", path, "sha256", &AtomicBool::new(false), |_, _| {});
        let previous = verify().unwrap();
        let modified = file.metadata().unwrap().modified().unwrap();
        hash_cache::cache_hash_scoped(path, "sha256", "raw-file:raw", previous.clone());
        std::fs::write(&file, b"xyz").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert_eq!(file.metadata().unwrap().modified().unwrap(), modified);
        let fresh = verify().unwrap();
        assert_ne!(fresh, previous);
        assert_eq!(fresh, raw::verify(path, "sha256").unwrap());
    }

    #[test]
    fn closed_batch_never_starts_or_returns_a_raw_verification() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("image.dd");
        let path = file.to_str().unwrap();
        let closed = AtomicBool::new(true);
        let stopped = hash_batch_file("raw", path, "sha256", &closed, |_, _| panic!());
        assert_eq!(stopped.unwrap_err(), super::super::ewf::CANCELLED);
        std::fs::write(&file, b"abc").unwrap();
        closed.store(false, Ordering::Release);
        let stopped = hash_batch_file("raw", path, "sha256", &closed, |_, _| {
            closed.store(true, Ordering::Release);
        });
        assert_eq!(stopped.unwrap_err(), super::super::ewf::CANCELLED);
    }

    #[test]
    fn batch_hash_rechecks_changed_or_missing_raw_companions() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("disk.001");
        let middle = dir.path().join("disk.002");
        let whole = dir.path().join("reference.dd");
        std::fs::write(&first, b"abc").unwrap();
        std::fs::write(&middle, b"def").unwrap();
        std::fs::write(dir.path().join("disk.003"), b"ghi").unwrap();
        let path = first.to_str().unwrap();
        let verify = || hash_batch_file("raw", path, "sha256", &AtomicBool::new(false), |_, _| {});
        let original = verify().unwrap();
        let scope = "raw-file:raw";
        assert!(hash_cache::get_cached_hash_scoped(path, "sha256", scope).is_none());

        // A legacy cache entry still matches the unchanged first segment.
        hash_cache::cache_hash_scoped(path, "sha256", scope, original.clone());
        std::fs::write(&middle, b"xyz").unwrap();
        std::fs::write(&whole, b"abcxyzghi").unwrap();
        let updated = verify().unwrap();
        assert_ne!(updated, original);
        assert_eq!(
            updated,
            raw::verify(whole.to_str().unwrap(), "sha256").unwrap()
        );

        std::fs::remove_file(&middle).unwrap();
        assert!(verify().unwrap_err().contains("disk.002"));
    }

    #[test]
    fn cached_digest_cannot_make_invalid_containers_verify() {
        let dir = tempfile::tempdir().unwrap();
        for (kind, scope) in [
            ("AD1", "ad1-verification-v2"),
            ("E01", "decoded-ewf-v2"),
            ("Ex01", "decoded-ewf-v2"),
            ("AFF4", "decoded-aff4-v2"),
        ] {
            let file = dir.path().join(format!("case.{kind}"));
            std::fs::write(&file, b"Not a valid container").unwrap();
            let path = file.to_str().unwrap();
            hash_cache::cache_hash_scoped(path, "sha256", scope, "a".repeat(64));
            let result = hash_batch_file(kind, path, "sha256", &AtomicBool::new(false), |_, _| {});
            assert!(result.is_err(), "{kind} accepted invalid evidence");
        }
    }

    #[test]
    fn batch_reverification_detects_changed_ewf_with_original_timestamps() {
        use libewf_ffi::{EwfCompression, EwfFormat, EwfWriter, EwfWriterConfig};
        use std::io::{Read, Seek, SeekFrom, Write};
        if !libewf_ffi::is_available() {
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("image");
        let data = vec![42u8; 2 * 1024 * 1024];
        let mut writer = EwfWriter::create(
            &base,
            EwfWriterConfig {
                format: EwfFormat::Encase6,
                compression: EwfCompression::None,
                segment_size: 768 * 1024,
                media_size: Some(data.len() as u64),
                ..Default::default()
            },
        )
        .unwrap();
        writer.write_all(&data).unwrap();
        writer.close().unwrap();

        let first = base.with_extension("E01");
        let hash = |cb: &mut dyn FnMut(u64, u64)| {
            hash_batch_file(
                "E01",
                first.to_str().unwrap(),
                "sha256",
                &AtomicBool::new(false),
                cb,
            )
        };
        let original = hash(&mut |_, _| {}).unwrap();
        assert_eq!(original.len(), 64);
        let second = base.with_extension("E02");
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(second)
            .unwrap();
        let before = file.metadata().unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        let offset = bytes
            .windows(128)
            .position(|window| window == &data[..128])
            .unwrap();
        file.seek(SeekFrom::Start(offset as u64)).unwrap();
        file.write_all(&[0]).unwrap();
        file.sync_all().unwrap();
        file.set_modified(before.modified().unwrap()).unwrap();
        assert_eq!(file.metadata().unwrap().len(), before.len());
        assert_eq!(
            file.metadata().unwrap().modified().unwrap(),
            before.modified().unwrap()
        );
        drop(file);
        let mut complete = false;
        assert!(hash(&mut |done, total| complete |= done == total).is_err());
        assert!(!complete);
    }

    #[test]
    fn validate_batch_hash_request_normalizes_algorithm_and_overrides() {
        let files = vec![batch_file("/cases/evidence.bin", "raw")];
        let mut overrides = HashMap::new();
        overrides.insert(" SSD ".to_string(), 3);

        let (display, worker, overrides) =
            validate_batch_hash_request(&files, "sha-256", Some(overrides)).unwrap();

        assert_eq!(display, "SHA-256");
        assert_eq!(worker, "sha256");
        assert_eq!(overrides.get("ssd"), Some(&3));
    }

    #[test]
    fn validate_batch_hash_request_rejects_excessive_file_count() {
        let files: Vec<_> = (0..=MAX_BATCH_HASH_FILES)
            .map(|index| batch_file(&format!("/cases/{index}.bin"), "raw"))
            .collect();

        let err = validate_batch_hash_request(&files, "sha256", None).unwrap_err();

        assert!(err.contains("exceeding limit"));
    }

    #[test]
    fn validate_batch_hash_request_rejects_empty_path() {
        let files = vec![batch_file(" ", "raw")];

        let err = validate_batch_hash_request(&files, "sha256", None).unwrap_err();

        assert!(err.contains("batch path cannot be empty"));
    }

    #[test]
    fn validate_batch_hash_request_rejects_oversized_container_type() {
        let files = vec![batch_file(
            "/cases/evidence.bin",
            &"r".repeat(MAX_HASH_SOURCE_CONTAINER_TYPE_CHARS + 1),
        )];

        let err = validate_batch_hash_request(&files, "sha256", None).unwrap_err();

        assert!(err.contains("batch containerType exceeds limit"));
    }

    #[test]
    fn validate_batch_hash_request_rejects_unknown_algorithm() {
        let files = vec![batch_file("/cases/evidence.bin", "raw")];

        let err = validate_batch_hash_request(&files, "rot13", None).unwrap_err();

        assert!(err.contains("Unsupported hash algorithm"));
    }

    #[test]
    fn validate_batch_hash_overrides_rejects_unknown_key() {
        let mut overrides = HashMap::new();
        overrides.insert("gpu".to_string(), 1);

        let err = validate_batch_hash_overrides(overrides).unwrap_err();

        assert!(err.contains("Unknown batch hash concurrency override key"));
    }

    #[test]
    fn validate_batch_hash_overrides_rejects_excessive_value() {
        let mut overrides = HashMap::new();
        overrides.insert("ssd".to_string(), MAX_BATCH_HASH_CONCURRENCY_OVERRIDE + 1);

        let err = validate_batch_hash_overrides(overrides).unwrap_err();

        assert!(err.contains("exceeding limit"));
    }
}
