// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Raw disk image (.dd/.img) export commands
//!
//! Creates raw (dd-style) forensic images from evidence files or devices.
//! Unlike E01, raw images have no container format — they are a byte-for-byte
//! copy with optional segmentation and concurrent hash computation.
//!
//! Safety validations and helpers are shared with the EWF exporter via
//! [`crate::services::acquisition::image`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use tauri::{Emitter, Window};
use tracing::{debug, info, warn};

use crate::services::acquisition::image::{
    checked_segment_write_len, checked_stream_read_size, format_byte_size, is_system_boot_volume,
    nix_stat, validate_snapshot_byte_count, walk_dir_files,
};

const MAX_RAW_SOURCE_PATHS: usize = 10_000;
const MAX_RAW_SOURCE_FILES: usize = 250_000;

// =============================================================================
// Types
// =============================================================================

/// Cancel flags for in-progress raw exports, keyed by output path.
static RAW_CANCEL_FLAGS: LazyLock<Mutex<HashMap<String, Arc<AtomicBool>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug)]
struct RawCancelRegistration {
    output_path: String,
}

impl Drop for RawCancelRegistration {
    fn drop(&mut self) {
        cleanup_cancel_flag(&self.output_path);
    }
}

#[derive(Debug, Default)]
struct CreatedRawSegments {
    paths: Vec<PathBuf>,
    cleanup_on_drop: bool,
}

impl CreatedRawSegments {
    fn new() -> Self {
        Self {
            paths: Vec::new(),
            cleanup_on_drop: true,
        }
    }

    fn record(&mut self, path: impl Into<PathBuf>) {
        self.paths.push(path.into());
    }

    fn disarm(&mut self) {
        self.cleanup_on_drop = false;
    }
}

impl Drop for CreatedRawSegments {
    fn drop(&mut self) {
        if self.cleanup_on_drop {
            cleanup_created_raw_segments(&self.paths);
        }
    }
}

/// Options for creating a raw disk image
#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawExportOptions {
    /// Reopen the closed image and compare its SHA-256 with the source stream (default true).
    pub verify_after_write: Option<bool>,
    /// Explicit salvage only. A filled image never qualifies for verified success.
    #[serde(default)]
    pub zero_fill_unreadable: bool,
    /// Source file/device paths to image
    pub source_paths: Vec<String>,
    /// Output path (base, without extension — .dd will be appended)
    pub output_path: String,
    /// Segment/split size in bytes (0 = no splitting)
    pub segment_size: Option<u64>,
    /// Compute MD5 hash during imaging
    pub compute_md5: Option<bool>,
    /// Compute SHA-1 hash during imaging
    pub compute_sha1: Option<bool>,
    /// Compute SHA-256 hash during imaging
    pub compute_sha256: Option<bool>,
    /// Case number (for companion file)
    pub case_number: Option<String>,
    /// Evidence number (for companion file)
    pub evidence_number: Option<String>,
    /// Examiner name (for companion file)
    pub examiner_name: Option<String>,
    /// Description (for companion file)
    pub description: Option<String>,
    /// Notes (for companion file)
    pub notes: Option<String>,
}

/// Progress event payload for raw export
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawExportProgress {
    pub output_path: String,
    pub current_file: String,
    pub file_index: usize,
    pub total_files: usize,
    pub bytes_written: u64,
    pub total_bytes: u64,
    pub percent: f64,
    pub phase: String,
    pub current_segment: usize,
}

/// Result of a completed raw export
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawExportResult {
    /// Present only after a successful comparison with the original bytes.
    pub verified_sha256: Option<String>,
    pub manifest: super::acquisition_manifest::Receipt,
    pub output_path: String,
    pub bytes_written: u64,
    pub files_included: usize,
    pub segments_created: usize,
    pub md5_hash: Option<String>,
    pub sha1_hash: Option<String>,
    pub sha256_hash: Option<String>,
    pub duration_ms: u64,
}

// =============================================================================
// Helpers
// =============================================================================

/// Generate the path for a given segment number.
/// Segment 1 → base.dd, segment 2 → base.002, segment 3 → base.003, etc.
fn segment_path(base: &str, segment: usize) -> String {
    if segment <= 1 {
        format!("{}.dd", base)
    } else {
        format!("{}.{:03}", base, segment)
    }
}

fn checked_raw_total_size_add(total: u64, addition: u64, path: &Path) -> Result<u64, String> {
    total.checked_add(addition).ok_or_else(|| {
        format!(
            "Raw export total size overflow while adding {} bytes from {} to current total {} bytes",
            addition,
            path.display(),
            total
        )
    })
}

fn validate_raw_export_options(options: &RawExportOptions) -> Result<(), String> {
    if options.output_path.trim().is_empty() {
        return Err("Raw export output path is required".to_string());
    }
    if options.source_paths.is_empty() {
        return Err("Raw export requires at least one source path".to_string());
    }
    if options.source_paths.len() > MAX_RAW_SOURCE_PATHS {
        return Err(format!(
            "Raw export requested {} source paths, exceeding limit {}",
            options.source_paths.len(),
            MAX_RAW_SOURCE_PATHS
        ));
    }
    if options
        .source_paths
        .iter()
        .any(|source_path| source_path.trim().is_empty())
    {
        return Err("Raw export source paths cannot be empty".to_string());
    }

    Ok(())
}

fn register_raw_cancel_flag(
    output_path: &str,
    cancel_flag: Arc<AtomicBool>,
) -> Result<RawCancelRegistration, String> {
    let mut flags = RAW_CANCEL_FLAGS.lock().map_err(|e| e.to_string())?;
    if flags.contains_key(output_path) {
        return Err(format!(
            "A raw export is already running for output path: {}",
            output_path
        ));
    }
    flags.insert(output_path.to_string(), cancel_flag);
    Ok(RawCancelRegistration {
        output_path: output_path.to_string(),
    })
}

fn push_raw_source_file(
    file_sizes: &mut Vec<(String, u64)>,
    path: String,
    size: u64,
) -> Result<(), String> {
    if file_sizes.len() >= MAX_RAW_SOURCE_FILES {
        return Err(format!(
            "Raw export expanded to more than {} source files",
            MAX_RAW_SOURCE_FILES
        ));
    }
    file_sizes.push((path, size));
    Ok(())
}

fn ensure_raw_segment_available(path: &str) -> Result<(), String> {
    if Path::new(path).exists() {
        Err(format!(
            "Raw export output segment already exists and will not be overwritten: {}",
            path
        ))
    } else {
        Ok(())
    }
}

fn cleanup_created_raw_segments(paths: &[PathBuf]) -> usize {
    let mut removed = 0usize;
    for path in paths.iter().rev() {
        match std::fs::remove_file(path) {
            Ok(()) => {
                removed += 1;
                info!("Removed incomplete raw export segment: {}", path.display());
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                warn!(
                    "Failed to remove incomplete raw export segment {}: {}",
                    path.display(),
                    err
                );
            }
        }
    }
    removed
}

// =============================================================================
// Tauri Commands
// =============================================================================

/// Create a raw disk image (.dd) from source files/devices
///
/// Streams source data to output with optional segmentation and integrity hashing.
/// Progress is reported via `"raw-export-progress"` events.
#[tauri::command]
pub async fn raw_create_image(
    options: RawExportOptions,
    window: Window,
) -> Result<RawExportResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        create_image(options, |progress| {
            let _ = window.emit("raw-export-progress", progress);
        })
    })
    .await
    .map_err(|e| format!("Raw image task failed: {e}"))?
}

pub(crate) fn create_image(
    options: RawExportOptions,
    mut emit: impl FnMut(RawExportProgress),
) -> Result<RawExportResult, String> {
    let started = chrono::Utc::now().to_rfc3339();
    let verify = options.verify_after_write.unwrap_or(true);
    let write_percent = if verify { 50.0 } else { 99.0 };
    let start = std::time::Instant::now();
    validate_raw_export_options(&options)?;

    info!(
        "Creating raw image at: {} (sources={}, segment_size={:?})",
        options.output_path,
        options.source_paths.len(),
        options.segment_size
    );

    // Set up cancel flag
    let cancel_flag = Arc::new(AtomicBool::new(false));
    let _cancel_registration = register_raw_cancel_flag(&options.output_path, cancel_flag.clone())?;

    // --- Safety validations ---

    // Refuse to image the running system's boot volume
    for path_str in &options.source_paths {
        let canon =
            std::fs::canonicalize(path_str).unwrap_or_else(|_| Path::new(path_str).to_path_buf());
        if is_system_boot_volume(&canon) {
            return Err(format!(
                "Refusing to image the system boot volume ({}). Imaging the running OS disk can produce inconsistent data. \
                 Use an external boot environment or a write-blocker for system drive acquisition.",
                path_str
            ));
        }
    }

    // Verify output destination is NOT on any of the source volumes
    let output_dir = Path::new(&options.output_path)
        .parent()
        .unwrap_or_else(|| Path::new(&options.output_path));
    let output_canon =
        std::fs::canonicalize(output_dir).unwrap_or_else(|_| output_dir.to_path_buf());
    for path_str in &options.source_paths {
        let source_canon =
            std::fs::canonicalize(path_str).unwrap_or_else(|_| Path::new(path_str).to_path_buf());
        if output_canon.starts_with(&source_canon) || source_canon.starts_with(&output_canon) {
            return Err(format!(
                "Output destination ({}) overlaps with source ({}). \
                 Writing the image to the same volume being imaged will corrupt the output. \
                 Please choose a destination on a different volume.",
                output_dir.display(),
                path_str,
            ));
        }
    }

    let mut media = super::physical_media::Media::probe(
        &options.source_paths,
        &options.output_path,
        options.zero_fill_unreadable,
    )?;
    if options.zero_fill_unreadable && media.is_none() {
        return Err("Sector recovery requires a single physical device.".into());
    }
    // Calculate total size of source files (directories are walked recursively)
    let mut total_bytes: u64 = 0;
    let mut file_sizes: Vec<(String, u64)> = Vec::new();
    for path_str in &options.source_paths {
        let path = Path::new(path_str);
        if let Some(device) = &media {
            total_bytes = device.size;
            file_sizes.push((path_str.clone(), total_bytes));
            break;
        }
        if !path.exists() {
            return Err(format!("Source file does not exist: {}", path_str));
        }
        if path.is_dir() {
            let dir_files = walk_dir_files(path)?;
            if dir_files.is_empty() {
                warn!("Directory contains no files: {}", path_str);
            }
            for (fpath, fsize) in dir_files {
                total_bytes = checked_raw_total_size_add(total_bytes, fsize, Path::new(&fpath))?;
                push_raw_source_file(&mut file_sizes, fpath, fsize)?;
            }
            info!(
                "Expanded directory {} into {} files",
                path_str,
                file_sizes.len()
            );
        } else {
            let metadata = std::fs::metadata(path)
                .map_err(|e| format!("Failed to read metadata for {}: {}", path_str, e))?;
            let size = metadata.len();
            total_bytes = checked_raw_total_size_add(total_bytes, size, path)?;
            push_raw_source_file(&mut file_sizes, path_str.clone(), size)?;
        }
    }

    if total_bytes == 0 {
        return Err("Cannot image empty or unknown-length raw media".into());
    }

    // Check destination has enough free space
    if let Ok(dest_meta) = nix_stat(&output_canon) {
        let avail = dest_meta.available_space;
        if total_bytes > avail {
            let need = format_byte_size(total_bytes);
            let have = format_byte_size(avail);
            return Err(format!(
                "Insufficient disk space on the destination volume. \
                 The source data is approximately {} but only {} is available. \
                 Free up space or choose a different destination.",
                need, have
            ));
        }
    }

    // Emit initial progress
    emit(RawExportProgress {
        output_path: options.output_path.clone(),
        current_file: String::new(),
        file_index: 0,
        total_files: file_sizes.len(),
        bytes_written: 0,
        total_bytes,
        percent: 0.0,
        phase: "Initializing".to_string(),
        current_segment: 1,
    });

    // Set up streaming hashers
    let compute_md5 = options.compute_md5.unwrap_or(true);
    let compute_sha1 = options.compute_sha1.unwrap_or(false);
    let compute_sha256 = options.compute_sha256.unwrap_or(true);

    use md5::Digest as _;
    let mut md5_hasher: Option<md5::Md5> = if compute_md5 {
        Some(md5::Md5::new())
    } else {
        None
    };
    let mut sha1_hasher: Option<sha1::Sha1> = if compute_sha1 {
        Some(sha1::Sha1::new())
    } else {
        None
    };
    let mut sha256_hasher = sha2::Sha256::new();
    let segment_size = options.segment_size.unwrap_or(0);
    let chunk_size: usize = 1024 * 1024; // 1 MB read chunks

    let mut global_bytes_written: u64 = 0;
    let mut current_segment: usize = 1;
    let mut segment_bytes_written: u64 = 0;

    // Open first output segment
    let pending = crate::services::acquisition::verify::PendingImage::begin(
        &options.output_path,
        std::path::PathBuf::from(segment_path(&options.output_path, 1)),
        total_bytes,
    )?;
    let mut created_segments = CreatedRawSegments::new();
    let first_seg_path = segment_path(&options.output_path, current_segment);
    ensure_raw_segment_available(&first_seg_path)?;
    let mut output_file = std::fs::File::create_new(&first_seg_path)
        .map_err(|e| format!("Failed to create output file {}: {}", first_seg_path, e))?;
    created_segments.record(&first_seg_path);

    for (file_idx, (path_str, file_size)) in file_sizes.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            warn!("Raw export cancelled");
            return Err("Export cancelled".to_string());
        }

        let filename = Path::new(path_str)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path_str.clone());

        debug!(
            "Writing file {}/{}: {}",
            file_idx + 1,
            file_sizes.len(),
            filename
        );

        // Emit file start progress
        emit(RawExportProgress {
            output_path: options.output_path.clone(),
            current_file: filename.clone(),
            file_index: file_idx + 1,
            total_files: file_sizes.len(),
            bytes_written: global_bytes_written,
            total_bytes,
            percent: if total_bytes > 0 {
                (global_bytes_written as f64 / total_bytes as f64) * write_percent
            } else {
                0.0
            },
            phase: format!("Writing {}", filename),
            current_segment,
        });

        // Read and write file in chunks
        let mut ordinary = if media.is_none() {
            crate::services::acquisition::manifest::check_evidence(path_str)?;
            Some(
                std::fs::File::open(path_str)
                    .map_err(|e| format!("Failed to open {path_str}: {e}"))?,
            )
        } else {
            None
        };
        let mut buf = vec![0u8; chunk_size];
        let mut file_bytes_written = 0u64;

        loop {
            if cancel_flag.load(Ordering::Relaxed) {
                warn!("Raw export cancelled during write");
                return Err("Export cancelled".to_string());
            }

            let remaining_for_file = file_size.saturating_sub(file_bytes_written);
            if remaining_for_file == 0 {
                break;
            }
            let read_size = checked_stream_read_size(remaining_for_file, chunk_size)?;

            use std::io::Read;
            let bytes_read = if let Some(device) = media.as_mut() {
                device.read(
                    file_bytes_written,
                    &mut buf[..read_size],
                    &cancel_flag,
                    |_| Ok(()),
                )?
            } else {
                ordinary
                    .as_mut()
                    .ok_or("Missing acquisition source")?
                    .read(&mut buf[..read_size])
                    .map_err(|e| {
                        format!("Failed to read {path_str} at byte {file_bytes_written}: {e}")
                    })?
            };
            if bytes_read == 0 {
                validate_snapshot_byte_count(
                    "Raw export",
                    Path::new(path_str),
                    *file_size,
                    file_bytes_written,
                )?;
                break;
            }

            let data = &buf[..bytes_read];

            // Update hashers
            if let Some(ref mut h) = md5_hasher {
                h.update(data);
            }
            if let Some(ref mut h) = sha1_hasher {
                h.update(data);
            }
            sha256_hasher.update(data);

            // Handle segmentation: split data across segments if needed
            let mut data_offset = 0;
            while data_offset < bytes_read {
                let remaining_in_chunk = bytes_read - data_offset;

                if segment_size > 0 {
                    if segment_bytes_written >= segment_size {
                        output_file.sync_all().map_err(|e| {
                            format!("Failed to sync segment {current_segment}: {e}")
                        })?;
                        drop(output_file);
                        current_segment += 1;
                        segment_bytes_written = 0;
                        let next_seg = segment_path(&options.output_path, current_segment);
                        ensure_raw_segment_available(&next_seg)?;
                        output_file = std::fs::File::create_new(&next_seg).map_err(|e| {
                            format!("Failed to create segment file {}: {}", next_seg, e)
                        })?;
                        created_segments.record(&next_seg);
                        info!("Opened segment {} at {}", current_segment, next_seg);
                    }

                    let space_in_segment = segment_size.saturating_sub(segment_bytes_written);
                    let write_len =
                        checked_segment_write_len(remaining_in_chunk, space_in_segment)?;
                    if write_len == 0 {
                        return Err("Raw export segment write made no progress".to_string());
                    }

                    use std::io::Write;
                    output_file
                        .write_all(&data[data_offset..data_offset + write_len])
                        .map_err(|e| {
                            format!("Failed to write to segment {}: {}", current_segment, e)
                        })?;

                    data_offset += write_len;
                    segment_bytes_written = segment_bytes_written.saturating_add(write_len as u64);
                    global_bytes_written = global_bytes_written.saturating_add(write_len as u64);
                    file_bytes_written = file_bytes_written.saturating_add(write_len as u64);
                } else {
                    // No segmentation — write all at once
                    use std::io::Write;
                    output_file
                        .write_all(&data[data_offset..])
                        .map_err(|e| format!("Failed to write output: {}", e))?;
                    global_bytes_written =
                        global_bytes_written.saturating_add(remaining_in_chunk as u64);
                    file_bytes_written =
                        file_bytes_written.saturating_add(remaining_in_chunk as u64);
                    data_offset = bytes_read;
                }
            }

            // Emit progress every 1 MB
            if global_bytes_written % (1024 * 1024) < chunk_size as u64 {
                emit(RawExportProgress {
                    output_path: options.output_path.clone(),
                    current_file: filename.clone(),
                    file_index: file_idx + 1,
                    total_files: file_sizes.len(),
                    bytes_written: global_bytes_written,
                    total_bytes,
                    percent: if total_bytes > 0 {
                        (global_bytes_written as f64 / total_bytes as f64) * write_percent
                    } else {
                        100.0
                    },
                    phase: format!("Writing {}", filename),
                    current_segment,
                });
            }
        }

        if let Some(file) = ordinary {
            let metadata = file
                .metadata()
                .map_err(|e| format!("Cannot recheck {path_str}: {e}"))?;
            if metadata.is_file() && metadata.len() != *file_size {
                return Err(format!(
                "Source size changed during acquisition: {path_str} (expected {file_size}, now {})",
                metadata.len()
            ));
            }
        }
        validate_snapshot_byte_count(
            "Raw export",
            Path::new(path_str),
            *file_size,
            file_bytes_written,
        )?;
    }

    validate_snapshot_byte_count(
        "Raw export total",
        Path::new(&options.output_path),
        total_bytes,
        global_bytes_written,
    )?;

    // Flush and close last segment
    {
        use std::io::Write;
        output_file
            .flush()
            .map_err(|e| format!("Failed to flush output: {}", e))?;
    }
    output_file
        .sync_all()
        .map_err(|e| format!("Failed to sync segment {current_segment}: {e}"))?;
    drop(output_file);
    created_segments.disarm();
    let media_result = media.as_mut().map(|device| device.finish()).transpose();

    // Compute final hashes
    let md5_hex = md5_hasher.map(|h| hex::encode(h.finalize()));
    let sha1_hex = sha1_hasher.map(|h| hex::encode(h.finalize()));
    let sha256_hex = hex::encode(sha256_hasher.finalize());

    // Emit finalization progress
    emit(RawExportProgress {
        output_path: options.output_path.clone(),
        current_file: String::new(),
        file_index: file_sizes.len(),
        total_files: file_sizes.len(),
        bytes_written: global_bytes_written,
        total_bytes,
        percent: write_percent,
        phase: "Finalizing...".to_string(),
        current_segment,
    });

    let stream_sha256 = sha256_hex.clone();
    let paths = &created_segments.paths;
    let prepared = crate::services::acquisition::manifest::Capture {
        base: options.output_path.clone(),
        format: "dd".into(),
        started,
        settings: serde_json::to_value(&options).map_err(|e| e.to_string())?,
        size: total_bytes,
        stream: stream_sha256.clone(),
        media: media.as_ref().map(|m| m.provenance()),
    }
    .prepare(paths.as_slice(), &cancel_flag)?;
    if let Err(error) = media_result {
        let receipt = prepared.publish(None, true)?;
        return Err(format!(
            "{error}. Manifest {} SHA-256 {}",
            receipt.path, receipt.sha256
        ));
    }

    // Keep the finalized output for diagnosis if readback fails. Never emit Complete on failure.
    let verified_sha256 = if let Some(expected) = verify.then_some(sha256_hex.clone()) {
        crate::services::acquisition::verify::verify_raw(
            &created_segments.paths,
            total_bytes,
            &expected,
            &cancel_flag,
            |percent| {
                emit(RawExportProgress {
                    output_path: options.output_path.clone(),
                    current_file: String::new(),
                    file_index: file_sizes.len(),
                    total_files: file_sizes.len(),
                    bytes_written: global_bytes_written,
                    total_bytes,
                    percent,
                    phase: "Verifying SHA-256".into(),
                    current_segment,
                })
            },
        )
        .map_err(|e| {
            format!(
                "Verification failed for {} (output retained): {e}",
                options.output_path
            )
        })?;
        Some(expected)
    } else {
        None
    };

    // Unregister under the same mutex used to accept cancellation.
    drop(_cancel_registration);
    if cancel_flag.load(Ordering::Relaxed) {
        return Err("Acquisition cancelled. Finalized output retained as unverified.".into());
    }
    let manifest = prepared.publish(verified_sha256.as_deref(), false)?;
    pending.finish()?;
    let duration = start.elapsed();

    // Emit completion
    emit(RawExportProgress {
        output_path: options.output_path.clone(),
        current_file: String::new(),
        file_index: file_sizes.len(),
        total_files: file_sizes.len(),
        bytes_written: global_bytes_written,
        total_bytes,
        percent: 100.0,
        phase: "Complete".to_string(),
        current_segment,
    });

    let output_path_final = segment_path(&options.output_path, 1);

    info!(
        "Raw export complete: {} bytes written across {} segment(s) in {:.1}s",
        global_bytes_written,
        current_segment,
        duration.as_secs_f64()
    );

    Ok(RawExportResult {
        verified_sha256,
        manifest,
        output_path: output_path_final,
        bytes_written: global_bytes_written,
        files_included: file_sizes.len(),
        segments_created: current_segment,
        md5_hash: md5_hex,
        sha1_hash: sha1_hex,
        sha256_hash: compute_sha256.then_some(sha256_hex),
        duration_ms: duration.as_millis() as u64,
    })
}

/// Cancel an in-progress raw image export
#[tauri::command]
pub fn raw_cancel_export(output_path: String) -> Result<bool, String> {
    let flags = RAW_CANCEL_FLAGS.lock().map_err(|e| e.to_string())?;
    if let Some(flag) = flags.get(&output_path) {
        flag.store(true, Ordering::Relaxed);
        info!("Cancelled raw export: {}", output_path);
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Helper to clean up cancel flag on exit (success or error)
fn cleanup_cancel_flag(output_path: &str) {
    if let Ok(mut flags) = RAW_CANCEL_FLAGS.lock() {
        flags.remove(output_path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_raw_total_size_add_sums_regular_values() {
        let path = Path::new("source.bin");

        assert_eq!(checked_raw_total_size_add(40, 2, path).unwrap(), 42);
    }

    #[test]
    fn checked_raw_total_size_add_rejects_overflow() {
        let path = Path::new("overflow-source.bin");
        let err = checked_raw_total_size_add(u64::MAX, 1, path).unwrap_err();

        assert!(err.contains("Raw export total size overflow"));
        assert!(err.contains("overflow-source.bin"));
    }

    #[test]
    fn validate_raw_export_options_rejects_missing_output_path() {
        let options = RawExportOptions {
            source_paths: vec!["source.bin".to_string()],
            output_path: "  ".to_string(),
            segment_size: None,
            zero_fill_unreadable: false,
            verify_after_write: None,
            compute_md5: None,
            compute_sha1: None,
            compute_sha256: None,
            case_number: None,
            evidence_number: None,
            examiner_name: None,
            description: None,
            notes: None,
        };

        let err = validate_raw_export_options(&options).unwrap_err();
        assert!(err.contains("output path is required"));
    }

    #[test]
    fn validate_raw_export_options_rejects_missing_sources() {
        let options = RawExportOptions {
            source_paths: Vec::new(),
            output_path: "/tmp/case/image".to_string(),
            segment_size: None,
            zero_fill_unreadable: false,
            verify_after_write: None,
            compute_md5: None,
            compute_sha1: None,
            compute_sha256: None,
            case_number: None,
            evidence_number: None,
            examiner_name: None,
            description: None,
            notes: None,
        };

        let err = validate_raw_export_options(&options).unwrap_err();
        assert!(err.contains("requires at least one source path"));
    }

    #[test]
    fn validate_raw_export_options_rejects_excessive_source_paths() {
        let options = RawExportOptions {
            source_paths: vec!["source.bin".to_string(); MAX_RAW_SOURCE_PATHS + 1],
            output_path: "/tmp/case/image".to_string(),
            segment_size: None,
            zero_fill_unreadable: false,
            verify_after_write: None,
            compute_md5: None,
            compute_sha1: None,
            compute_sha256: None,
            case_number: None,
            evidence_number: None,
            examiner_name: None,
            description: None,
            notes: None,
        };

        let err = validate_raw_export_options(&options).unwrap_err();
        assert!(err.contains("exceeding limit"));
    }

    #[test]
    fn validate_raw_export_options_rejects_empty_source_path() {
        let options = RawExportOptions {
            source_paths: vec!["source.bin".to_string(), " ".to_string()],
            output_path: "/tmp/case/image".to_string(),
            segment_size: None,
            zero_fill_unreadable: false,
            verify_after_write: None,
            compute_md5: None,
            compute_sha1: None,
            compute_sha256: None,
            case_number: None,
            evidence_number: None,
            examiner_name: None,
            description: None,
            notes: None,
        };

        let err = validate_raw_export_options(&options).unwrap_err();
        assert!(err.contains("source paths cannot be empty"));
    }

    #[test]
    fn push_raw_source_file_rejects_expansion_over_limit() {
        let mut file_sizes = vec![("source.bin".to_string(), 1); MAX_RAW_SOURCE_FILES];

        let err = push_raw_source_file(&mut file_sizes, "extra.bin".to_string(), 1).unwrap_err();

        assert!(err.contains("expanded to more than"));
        assert_eq!(file_sizes.len(), MAX_RAW_SOURCE_FILES);
    }

    #[test]
    fn register_raw_cancel_flag_rejects_duplicate_output_path() {
        let output_path = format!(
            "/tmp/core-ffx-raw-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        cleanup_cancel_flag(&output_path);

        let registration =
            register_raw_cancel_flag(&output_path, Arc::new(AtomicBool::new(false))).unwrap();
        let err =
            register_raw_cancel_flag(&output_path, Arc::new(AtomicBool::new(false))).unwrap_err();
        drop(registration);
        cleanup_cancel_flag(&output_path);

        assert!(err.contains("already running"));
    }

    #[test]
    fn raw_cancel_registration_cleans_up_on_drop() {
        let output_path = format!(
            "/tmp/core-ffx-raw-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        cleanup_cancel_flag(&output_path);

        {
            let _registration =
                register_raw_cancel_flag(&output_path, Arc::new(AtomicBool::new(false))).unwrap();
            assert!(raw_cancel_export(output_path.clone()).unwrap());
        }

        assert!(!raw_cancel_export(output_path).unwrap());
    }

    #[test]
    fn ensure_raw_segment_available_rejects_existing_file() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_string_lossy().to_string();

        let err = ensure_raw_segment_available(&path).unwrap_err();

        assert!(err.contains("already exists"));
    }

    #[test]
    fn cleanup_created_raw_segments_removes_recorded_files() {
        let dir = tempfile::TempDir::new().unwrap();
        let first = dir.path().join("image.dd");
        let second = dir.path().join("image.002");
        std::fs::write(&first, b"partial").unwrap();
        std::fs::write(&second, b"partial").unwrap();

        let removed = cleanup_created_raw_segments(&[first.clone(), second.clone()]);

        assert_eq!(removed, 2);
        assert!(!first.exists());
        assert!(!second.exists());
    }

    #[test]
    fn created_raw_segments_drop_cleans_when_armed() {
        let dir = tempfile::TempDir::new().unwrap();
        let segment = dir.path().join("image.dd");
        std::fs::write(&segment, b"partial").unwrap();

        {
            let mut created = CreatedRawSegments::new();
            created.record(&segment);
        }

        assert!(!segment.exists());
    }

    #[test]
    fn created_raw_segments_disarm_preserves_files() {
        let dir = tempfile::TempDir::new().unwrap();
        let segment = dir.path().join("image.dd");
        std::fs::write(&segment, b"complete").unwrap();

        {
            let mut created = CreatedRawSegments::new();
            created.record(&segment);
            created.disarm();
        }

        assert!(segment.exists());
    }

    #[test]
    fn segment_path_uses_dd_for_first_segment() {
        assert_eq!(segment_path("/case/image", 1), "/case/image.dd");
        assert_eq!(segment_path("/case/image", 0), "/case/image.dd");
        assert_eq!(segment_path("/case/image", 2), "/case/image.002");
    }
}

#[cfg(test)]
mod readback_tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn split_raw_verifies_all_segments_and_detects_same_size_change() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        std::fs::create_dir(&out).unwrap();
        let src = dir.path().join("src");
        let data: Vec<u8> = (0..8193).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &data).unwrap();
        for (name, verify, damage) in [
            ("full", true, false),
            ("skip", false, false),
            ("damaged", true, true),
        ] {
            let options = serde_json::from_value(serde_json::json!({
                "sourcePaths": [src],
                "outputPath": out.join(name),
                "segmentSize": 4096,
                "computeMd5": false,
                "computeSha1": false,
                "computeSha256": false,
                "verifyAfterWrite": verify,
            }))
            .unwrap();
            let mut completed = false;
            let result = create_image(options, |p| {
                if damage && p.phase.starts_with("Finalizing") {
                    std::fs::write(out.join("damaged.002"), [0; 4096]).unwrap();
                }
                if p.phase == "Complete" {
                    completed = true;
                }
            });
            if damage {
                assert!(result.err().unwrap().contains("mismatch"));
                assert!(!completed);
                assert!(out.join("damaged.003").exists());
            } else {
                let result = result.unwrap();
                assert!(completed);
                assert_eq!(result.segments_created, 3);
                assert_eq!(
                    result.verified_sha256,
                    verify.then(|| hex::encode(Sha256::digest(&data)))
                );
            }
        }
    }

    #[test]
    fn round_trip_decoded_fixture_sample() {
        let data = crate::test_fixtures::decoded_sample();
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("output");
        std::fs::create_dir(&out).unwrap();
        let src = dir.path().join("sample");
        std::fs::write(&src, &data).unwrap();

        let options = serde_json::from_value(serde_json::json!({
            "sourcePaths":[src],"outputPath":out.join("raw"),"segmentSize":1048576
        }))
        .unwrap();
        let result = create_image(options, |_| {}).unwrap();
        assert_eq!(
            result.verified_sha256,
            Some(hex::encode(Sha256::digest(&data)))
        );
    }
}
