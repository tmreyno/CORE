// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use crate::common::{EvidenceByteSource, EvidenceSourceRef};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

const SQLITE_ARTIFACT_COPY_CHUNK_BYTES: usize = 1024 * 1024;

pub(super) fn copy_artifact_source(
    byte_source: &dyn EvidenceByteSource,
    expected_size: u64,
    source_id: &str,
    writer: &mut impl Write,
    label: &str,
) -> Result<(), String> {
    let mut offset = 0u64;

    while offset < expected_size {
        let remaining = expected_size - offset;
        let read_size = remaining.min(SQLITE_ARTIFACT_COPY_CHUNK_BYTES as u64) as usize;
        let chunk = byte_source.read_range(offset, read_size).map_err(|e| {
            format!("Failed to read {label} source {source_id} at offset {offset}: {e}")
        })?;

        if chunk.is_empty() {
            return Err(format!(
                "Short read materializing {label} source {source_id}: expected {expected_size} bytes but read {offset} bytes"
            ));
        }
        if chunk.len() as u64 > remaining {
            return Err(format!(
                "Invalid oversized read materializing {label} source {source_id}: {} bytes returned with {remaining} bytes remaining",
                chunk.len()
            ));
        }

        writer.write_all(&chunk).map_err(|e| {
            format!("Failed to write {label} source {source_id} at offset {offset}: {e}")
        })?;
        offset = checked_sqlite_copy_offset_add(offset, chunk.len(), source_id)?;
    }

    Ok(())
}

pub(super) fn checked_sqlite_copy_offset_add(
    offset: u64,
    bytes_read: usize,
    source_id: &str,
) -> Result<u64, String> {
    let bytes_read = u64::try_from(bytes_read).map_err(|_| {
        format!(
            "SQLite artifact source {source_id} returned a chunk length that does not fit in u64"
        )
    })?;
    offset.checked_add(bytes_read).ok_or_else(|| {
        format!(
            "SQLite artifact copy offset overflow for {source_id}: offset {offset} + {bytes_read} bytes"
        )
    })
}

pub(super) fn artifact_source_cache_key(source_ref: &EvidenceSourceRef, size: u64) -> String {
    let mut hasher = DefaultHasher::new();
    source_ref.display_id().hash(&mut hasher);
    size.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

pub(super) fn artifact_source_cache_get(
    cache: &LazyLock<Mutex<HashMap<String, PathBuf>>>,
    cache_key: &str,
) -> Option<PathBuf> {
    let path = cache.lock().ok()?.get(cache_key).cloned()?;
    if path.exists() {
        Some(path)
    } else {
        None
    }
}

pub(super) fn artifact_source_cache_insert(
    cache: &LazyLock<Mutex<HashMap<String, PathBuf>>>,
    max_entries: usize,
    cache_key: String,
    path: PathBuf,
) {
    let Ok(mut cache) = cache.lock() else {
        return;
    };
    if cache.len() >= max_entries {
        if let Some(first_key) = cache.keys().next().cloned() {
            cache.remove(&first_key);
        }
    }
    cache.insert(cache_key, path);
}
