// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use crate::common::EvidenceByteSource;
use std::io::Write;

const SQLITE_ARTIFACT_COPY_CHUNK_BYTES: usize = 1024 * 1024;

pub(super) fn copy_artifact_source(
    byte_source: &dyn EvidenceByteSource,
    expected_size: u64,
    source_id: &str,
    writer: &mut impl Write,
    label: &str,
) -> Result<(), String> {
    let check_size = || {
        let actual = byte_source.len().map_err(|e| e.to_string())?;
        if actual != expected_size {
            return Err(format!(
                "{label} size changed: expected {expected_size}, got {actual}"
            ));
        }
        Ok(())
    };
    check_size()?;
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
        if chunk.len() > read_size {
            return Err(format!(
                "Invalid oversized read materializing {label} source {source_id}: {} bytes returned for {read_size} requested",
                chunk.len()
            ));
        }

        writer.write_all(&chunk).map_err(|e| {
            format!("Failed to write {label} source {source_id} at offset {offset}: {e}")
        })?;
        offset = checked_sqlite_copy_offset_add(offset, chunk.len(), source_id)?;
    }

    check_size()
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
