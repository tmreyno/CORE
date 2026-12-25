// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! RAW Disk Image Parser
//!
//! This module provides parsing and verification for raw (dd-style) forensic
//! disk images, supporting both single-file and multi-segment formats.
//!
//! ## Supported Formats
//!
//! | Extension     | Description                           |
//! |---------------|---------------------------------------|
//! | `.dd`         | Standard dd-style raw image           |
//! | `.raw`        | Generic raw disk image                |
//! | `.img`        | Disk image (verify magic to disambiguate) |
//! | `.001`-`.999` | Multi-segment numbered format         |
//!
//! ## Multi-Segment Images
//!
//! Raw images can be split into numbered segments:
//!
//! ```text
//! evidence.001  ─┐
//! evidence.002   │  Combined: Single contiguous byte stream
//! evidence.003   │  representing the original disk image
//! evidence.004  ─┘
//! ```
//!
//! Segment discovery:
//! 1. Detect if input file has numeric extension (.001, .002, etc.)
//! 2. Scan directory for matching basename with sequential numbers
//! 3. Sort segments by number, verify no gaps
//! 4. Concatenate virtually for seamless reading
//!
//! ## RawHandle
//!
//! The `RawHandle` provides a virtual file-like interface over segmented images:
//!
//! ```rust
//! use ffx_raw::RawHandle;
//! let dir = tempfile::tempdir().unwrap();
//! let first = dir.path().join("disk.001");
//! std::fs::write(&first, [1; 512]).unwrap();
//! std::fs::write(dir.path().join("disk.002"), [2; 512]).unwrap();
//! let mut handle = RawHandle::open(first.to_str().unwrap()).unwrap();
//! let mut buf = [0u8; 1024];
//! assert_eq!(handle.total_size(), 1024);
//! assert_eq!(handle.read(&mut buf).unwrap(), buf.len());
//! assert_eq!(&buf[511..513], &[1, 2]);
//! ```
//!
//! ## Hash Verification
//!
//! High-performance hashing with algorithm-specific optimizations:
//!
//! | Algorithm | Implementation                              |
//! |-----------|---------------------------------------------|
//! | BLAKE3    | Memory-mapped I/O + rayon parallel hashing  |
//! | XXH3      | Memory-mapped I/O, extremely fast           |
//! | SHA-256   | Pipelined: async I/O → hasher thread        |
//! | MD5       | Pipelined I/O (legacy, not recommended)     |
//!
//! ```rust
//! use ffx_raw::verify_with_progress;
//! # let dir = tempfile::tempdir().unwrap();
//! # let file = dir.path().join("disk.raw");
//! # std::fs::write(&file, b"abc").unwrap();
//! # let path = file.to_str().unwrap();
//! let hash = verify_with_progress(path, "sha256", |done, total| {
//!     assert!(done <= total);
//! }).unwrap();
//! assert_eq!(hash, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
//! ```
//!
//! ## Forensic Notes
//!
//! - Raw images preserve **physical** disk layout (sector-by-sector)
//! - No compression or metadata - pure byte-for-byte copy
//! - Hash of raw image = hash of original disk
//! - Segment boundaries have NO forensic significance
//!   (they're just split points, not disk boundaries)
//! - For evidentiary purposes, always hash the **complete** image
//!
//! ## Performance
//!
//! Buffer sizes and threading are tuned for modern storage:
//! - 16MB I/O buffers for sequential throughput
//! - Memory-mapped I/O for >64MB files
//! - Parallel hashing for BLAKE3
//! - Pipelined I/O for other algorithms

// RAW disk image parser (.dd, .raw, .img, .001, .002, etc.)
// Supports single and multi-segment raw forensic images

use serde::Serialize;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use tracing::{debug, instrument, trace};

use ffx_common::{
    hash::{HashAlgorithm, StreamingHasher},
    segments::discover_numbered_segments,
    BUFFER_SIZE,
};
use ffx_errors::ContainerError;

// =============================================================================
// Public Types
// =============================================================================

#[derive(Serialize, Clone)]
pub struct RawInfo {
    pub segment_count: u32,
    pub total_size: u64,
    pub segment_sizes: Vec<u64>,
    pub segment_names: Vec<String>,
    pub first_segment: String,
    pub last_segment: String,
}

/// Raw image statistics
#[derive(Serialize, Clone)]
pub struct RawStats {
    /// Total number of segments
    pub segment_count: u32,
    /// Total size in bytes
    pub total_size: u64,
    /// Formatted total size (human readable)
    pub total_size_formatted: String,
    /// Size of largest segment
    pub largest_segment: u64,
    /// Size of smallest segment
    pub smallest_segment: u64,
    /// Average segment size
    pub average_segment_size: u64,
    /// Whether segments are uniform in size
    pub uniform_segments: bool,
    /// First segment filename
    pub first_segment: String,
    /// Last segment filename
    pub last_segment: String,
}

#[derive(Serialize)]
pub struct VerifyResult {
    pub algorithm: String,
    pub hash: String,
    pub total_size: u64,
    pub duration_secs: f64,
    pub throughput_mbs: f64,
}

// =============================================================================
// Raw Image Handle
// =============================================================================

pub struct RawHandle {
    segments: Vec<PathBuf>,
    segment_sizes: Vec<u64>,
    total_size: u64,
    current_segment: usize,
    current_file: Option<File>,
    position: u64,
}

impl RawHandle {
    /// Open a raw image (single or multi-segment)
    #[instrument(skip_all, fields(path))]
    pub fn open(path: &str) -> Result<Self, ContainerError> {
        debug!(path, "Opening raw image handle");
        let path_obj = Path::new(path);
        if !path_obj.exists() {
            return Err(ContainerError::FileNotFound(path.to_string()));
        }

        let (segments, segment_sizes) = discover_segments(path)?;
        let total_size: u64 = segment_sizes.iter().sum();

        debug!(
            segment_count = segments.len(),
            total_size, "Raw handle opened"
        );

        Ok(RawHandle {
            segments,
            segment_sizes,
            total_size,
            current_segment: 0,
            current_file: None,
            position: 0,
        })
    }

    /// Get total size of all segments
    pub fn total_size(&self) -> u64 {
        self.total_size
    }

    /// Get segment count
    pub fn segment_count(&self) -> usize {
        self.segments.len()
    }

    /// Read bytes at current position
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, ContainerError> {
        if self.position >= self.total_size {
            return Ok(0);
        }

        let mut total_read = 0;
        let mut remaining = buf.len();

        while remaining > 0 && self.position < self.total_size {
            // Find which segment we're in
            let (seg_idx, seg_offset) = self.position_to_segment(self.position);

            // Open segment if needed
            if self.current_segment != seg_idx || self.current_file.is_none() {
                self.current_segment = seg_idx;
                let file = File::open(&self.segments[seg_idx])
                    .map_err(|e| format!("Failed to open segment {}: {}", seg_idx, e))?;
                self.current_file = Some(file);
            }

            let file = self
                .current_file
                .as_mut()
                .expect("current_file set by preceding assignment");
            file.seek(SeekFrom::Start(seg_offset))
                .map_err(|e| format!("Seek failed: {}", e))?;

            // Calculate how much we can read from this segment
            let seg_remaining = self.segment_sizes[seg_idx] - seg_offset;
            let to_read = remaining.min(seg_remaining as usize);

            let bytes_read = file
                .read(&mut buf[total_read..total_read + to_read])
                .map_err(|e| format!("Read failed: {}", e))?;

            if bytes_read == 0 {
                break;
            }

            total_read += bytes_read;
            remaining -= bytes_read;
            self.position += bytes_read as u64;
        }

        Ok(total_read)
    }

    /// Convert absolute position to (segment_index, offset_within_segment)
    fn position_to_segment(&self, pos: u64) -> (usize, u64) {
        let mut offset = pos;
        for (idx, &size) in self.segment_sizes.iter().enumerate() {
            if offset < size {
                return (idx, offset);
            }
            offset -= size;
        }
        // Past end - return last segment
        let last = self.segments.len() - 1;
        (last, self.segment_sizes[last])
    }
}

// =============================================================================
// Public API
// =============================================================================

/// Get information about a raw image
#[instrument]
pub fn info(path: &str) -> Result<RawInfo, ContainerError> {
    debug!("Getting raw image info");
    let handle = RawHandle::open(path)?;

    // Extract just filenames for display
    let segment_names: Vec<String> = handle
        .segments
        .iter()
        .map(|p| {
            p.file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_default()
        })
        .collect();

    debug!(
        segment_count = handle.segment_count(),
        total_size = handle.total_size(),
        "Raw image info loaded"
    );

    Ok(RawInfo {
        segment_count: handle.segment_count() as u32,
        total_size: handle.total_size(),
        segment_sizes: handle.segment_sizes.clone(),
        segment_names,
        first_segment: handle
            .segments
            .first()
            .map(|p| {
                p.file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_default()
            })
            .unwrap_or_default(),
        last_segment: handle
            .segments
            .last()
            .map(|p| {
                p.file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_default()
            })
            .unwrap_or_default(),
    })
}

/// Get statistics about a raw image
#[instrument]
pub fn get_stats(path: &str) -> Result<RawStats, ContainerError> {
    debug!("Getting raw image stats");
    let info = info(path)?;

    let largest = info.segment_sizes.iter().max().copied().unwrap_or(0);
    let smallest = info.segment_sizes.iter().min().copied().unwrap_or(0);
    let average = if info.segment_count > 0 {
        info.total_size / info.segment_count as u64
    } else {
        0
    };

    // Check if segments are uniform (within 1% of each other)
    let uniform = if info.segment_count > 1 {
        let variance_threshold = largest / 100; // 1% variance allowed
        largest - smallest <= variance_threshold
    } else {
        true
    };

    // Format size for display
    let total_size_formatted = ffx_common::format_size(info.total_size);

    Ok(RawStats {
        segment_count: info.segment_count,
        total_size: info.total_size,
        total_size_formatted,
        largest_segment: largest,
        smallest_segment: smallest,
        average_segment_size: average,
        uniform_segments: uniform,
        first_segment: info.first_segment,
        last_segment: info.last_segment,
    })
}

/// Fast info - same as info() for raw images (no tree to skip)
#[instrument]
pub fn info_fast(path: &str) -> Result<RawInfo, ContainerError> {
    info(path)
}

/// Check if a file is a raw image (by extension)
pub fn is_raw(path: &str) -> Result<bool, ContainerError> {
    let lower = path.to_lowercase();

    // Check common raw extensions
    if lower.ends_with(".dd") || lower.ends_with(".raw") || lower.ends_with(".img") {
        trace!(path, "Detected as raw by extension");
        return Ok(true);
    }

    // Check numeric extensions (.001, .002, etc.)
    if let Some(ext_start) = lower.rfind('.') {
        let ext = &lower[ext_start + 1..];
        if ext.len() == 3 && ext.chars().all(|c| c.is_ascii_digit()) {
            return Ok(true);
        }
    }

    Ok(false)
}

/// Verify raw image with specified hash algorithm
pub fn verify(path: &str, algorithm: &str) -> Result<String, ContainerError> {
    verify_with_progress(path, algorithm, |_, _| {})
}

/// Verify with progress callback - OPTIMIZED with pipelined I/O and hashing
#[instrument(skip(progress_callback))]
pub fn verify_with_progress<F>(
    path: &str,
    algorithm: &str,
    progress_callback: F,
) -> Result<String, ContainerError>
where
    F: FnMut(u64, u64),
{
    debug!("Starting raw image verification");
    let handle = RawHandle::open(path)?;
    let total_size = handle.total_size();
    let algorithm_lower = algorithm.to_lowercase();

    // Validate algorithm
    let valid_algo = matches!(
        algorithm_lower.as_str(),
        "md5"
            | "sha1"
            | "sha-1"
            | "sha256"
            | "sha-256"
            | "sha512"
            | "sha-512"
            | "blake3"
            | "blake2"
            | "blake2b"
            | "xxh3"
            | "xxh64"
            | "crc32"
    );

    if !valid_algo {
        return Err(ContainerError::VerificationError(format!("Unsupported algorithm: {}. Supported: md5, sha1, sha256, sha512, blake3, blake2, xxh3, xxh64, crc32", algorithm)));
    }

    debug!(
        algorithm = algorithm_lower.as_str(),
        total_size, "Verifying with algorithm"
    );

    // For BLAKE3, use its built-in parallel hashing with memory-mapped I/O
    if algorithm_lower == "blake3" {
        return verify_blake3_optimized(&handle.segments, total_size, progress_callback);
    }

    // For XXH3, use memory-mapped I/O for maximum speed
    if algorithm_lower == "xxh3" {
        return verify_xxh3_optimized(&handle.segments, total_size, progress_callback);
    }

    // For other algorithms, use pipelined I/O -> hashing
    verify_pipelined(
        handle.segments,
        &algorithm_lower,
        total_size,
        progress_callback,
    )
}

/// BLAKE3 optimized path - uses memory-mapped I/O + rayon parallel hashing
fn verify_blake3_optimized<F>(
    segments: &[PathBuf],
    total_size: u64,
    mut progress_callback: F,
) -> Result<String, ContainerError>
where
    F: FnMut(u64, u64),
{
    use ffx_common::MMAP_THRESHOLD;
    use memmap2::Mmap;

    let mut hasher = StreamingHasher::new(HashAlgorithm::Blake3);
    let mut bytes_processed = 0u64;
    let report_interval = (total_size / 50).max(BUFFER_SIZE as u64); // Report ~50 times
    let mut last_report = 0u64;

    for seg_path in segments {
        let file = File::open(seg_path).map_err(|e| format!("Failed to open segment: {}", e))?;
        let seg_size = file
            .metadata()
            .map_err(|e| format!("Failed to get segment size: {}", e))?
            .len();

        // Use memory-mapped I/O for large segments (faster than buffered read)
        if seg_size >= MMAP_THRESHOLD {
            // SAFETY: File is opened read-only, mmap is safe for read access
            let mmap = unsafe { Mmap::map(&file) }
                .map_err(|e| format!("Failed to memory-map segment: {}", e))?;

            // Process in chunks for progress reporting
            let chunk_size = BUFFER_SIZE;
            for chunk in mmap.chunks(chunk_size) {
                hasher.update_parallel(chunk);
                bytes_processed += chunk.len() as u64;

                if bytes_processed - last_report >= report_interval {
                    progress_callback(bytes_processed, total_size);
                    last_report = bytes_processed;
                }
            }
        } else {
            // Small files: use buffered read
            use std::io::BufRead;
            let mut reader = std::io::BufReader::with_capacity(BUFFER_SIZE, file);

            loop {
                let buf = reader
                    .fill_buf()
                    .map_err(|e| format!("Read error: {}", e))?;
                let len = buf.len();
                if len == 0 {
                    break;
                }

                hasher.update_parallel(buf);
                reader.consume(len);

                bytes_processed += len as u64;
                if bytes_processed - last_report >= report_interval {
                    progress_callback(bytes_processed, total_size);
                    last_report = bytes_processed;
                }
            }
        }
    }

    ensure_verified_byte_count("BLAKE3", bytes_processed, total_size)?;
    progress_callback(total_size, total_size);
    Ok(hasher.finalize())
}

/// XXH3 optimized path - uses memory-mapped I/O for maximum speed
/// XXH3 is ~10x faster than SHA-256 for non-cryptographic checksums
fn verify_xxh3_optimized<F>(
    segments: &[PathBuf],
    total_size: u64,
    mut progress_callback: F,
) -> Result<String, ContainerError>
where
    F: FnMut(u64, u64),
{
    use ffx_common::MMAP_THRESHOLD;
    use memmap2::Mmap;
    use xxhash_rust::xxh3::Xxh3;

    let mut hasher = Xxh3::new();
    let mut bytes_processed = 0u64;
    let report_interval = (total_size / 50).max(BUFFER_SIZE as u64);
    let mut last_report = 0u64;

    for seg_path in segments {
        let file = File::open(seg_path).map_err(|e| format!("Failed to open segment: {}", e))?;
        let seg_size = file
            .metadata()
            .map_err(|e| format!("Failed to get segment size: {}", e))?
            .len();

        // Use memory-mapped I/O for large segments
        if seg_size >= MMAP_THRESHOLD {
            let mmap = unsafe { Mmap::map(&file) }
                .map_err(|e| format!("Failed to memory-map segment: {}", e))?;

            // Process in chunks for progress reporting
            let chunk_size = BUFFER_SIZE;
            for chunk in mmap.chunks(chunk_size) {
                hasher.update(chunk);
                bytes_processed += chunk.len() as u64;

                if bytes_processed - last_report >= report_interval {
                    progress_callback(bytes_processed, total_size);
                    last_report = bytes_processed;
                }
            }
        } else {
            // Small files: use buffered read
            use std::io::BufRead;
            let mut reader = std::io::BufReader::with_capacity(BUFFER_SIZE, file);

            loop {
                let buf = reader
                    .fill_buf()
                    .map_err(|e| format!("Read error: {}", e))?;
                let len = buf.len();
                if len == 0 {
                    break;
                }

                hasher.update(buf);
                reader.consume(len);

                bytes_processed += len as u64;
                if bytes_processed - last_report >= report_interval {
                    progress_callback(bytes_processed, total_size);
                    last_report = bytes_processed;
                }
            }
        }
    }

    ensure_verified_byte_count("XXH3", bytes_processed, total_size)?;
    progress_callback(total_size, total_size);
    Ok(format_xxh3_digest128(hasher.digest128()))
}

/// Pipelined verification: I/O thread feeds data to hashing thread
fn verify_pipelined<F>(
    segments: Vec<PathBuf>,
    algorithm: &str,
    total_size: u64,
    mut progress_callback: F,
) -> Result<String, ContainerError>
where
    F: FnMut(u64, u64),
{
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    let algo = algorithm.to_string();

    // Shared progress counter
    let bytes_hashed = Arc::new(AtomicU64::new(0));
    let bytes_hashed_clone = Arc::clone(&bytes_hashed);

    // Channel with 4 buffer slots for pipelining (allows I/O to stay ahead)
    let (tx, rx) = mpsc::sync_channel::<Option<Vec<u8>>>(4);

    // I/O thread: reads segments and sends buffers
    let io_handle = thread::spawn(move || -> Result<(), ContainerError> {
        for seg_path in &segments {
            let file = File::open(seg_path)
                .map_err(|e| format!("Failed to open segment {:?}: {}", seg_path, e))?;
            let mut reader = BufReader::with_capacity(BUFFER_SIZE, file);

            loop {
                let mut buf = vec![0u8; BUFFER_SIZE];
                let bytes_read = reader
                    .read(&mut buf)
                    .map_err(|e| ContainerError::IoError(format!("Read error: {}", e)))?;

                if bytes_read == 0 {
                    break;
                }

                buf.truncate(bytes_read);
                if tx.send(Some(buf)).is_err() {
                    return Err(ContainerError::InternalError(
                        "Hash thread terminated early".to_string(),
                    ));
                }
            }
        }
        // Signal completion
        let _ = tx.send(None);
        Ok(())
    });

    // Hashing thread: receives buffers and updates hash using StreamingHasher
    let hash_handle = thread::spawn(move || -> Result<String, ContainerError> {
        let mut hasher: StreamingHasher = algo.parse()?;

        // Process incoming buffers
        while let Ok(Some(buf)) = rx.recv() {
            let len = buf.len() as u64;
            hasher.update(&buf);
            bytes_hashed_clone.fetch_add(len, Ordering::Relaxed);
        }

        // Finalize and return hash
        Ok(hasher.finalize())
    });

    // Progress reporting in main thread
    let report_interval = (total_size / 100).max(1);
    let mut last_reported = 0u64;

    loop {
        let current = bytes_hashed.load(Ordering::Relaxed);
        if current >= total_size {
            break;
        }

        if current - last_reported >= report_interval {
            progress_callback(current, total_size);
            last_reported = current;
        }

        // Check if I/O thread finished
        if io_handle.is_finished() {
            break;
        }

        thread::sleep(std::time::Duration::from_millis(50));
    }

    // Wait for threads
    io_handle
        .join()
        .map_err(|_| "I/O thread panicked")?
        .map_err(|e| format!("I/O error: {}", e))?;

    let hash = hash_handle
        .join()
        .map_err(|_| "Hash thread panicked")?
        .map_err(|e| format!("Hash error: {}", e))?;

    let final_bytes_hashed = bytes_hashed.load(Ordering::Relaxed);
    ensure_verified_byte_count(algorithm, final_bytes_hashed, total_size)?;
    progress_callback(total_size, total_size);
    Ok(hash)
}

/// Result of verifying a single segment
#[derive(Serialize, Clone)]
pub struct SegmentVerifyResult {
    pub segment_name: String,
    pub segment_number: u32,
    pub algorithm: String,
    pub computed_hash: String,
    pub expected_hash: Option<String>,
    pub verified: Option<bool>, // None = no expected hash, Some(true) = match, Some(false) = mismatch
    pub size: u64,
    pub duration_secs: f64,
}

/// Verify a single segment file and return hash.
///
/// This is a thin wrapper around `ffx_common::hash_segment_with_progress`.
/// Use that function directly for new code.
#[instrument(skip(progress_callback))]
pub fn hash_single_segment<F>(
    segment_path: &str,
    algorithm: &str,
    progress_callback: F,
) -> Result<String, ContainerError>
where
    F: FnMut(u64, u64),
{
    ffx_common::hash_segment_with_progress(segment_path, algorithm, progress_callback)
}

/// Get all segment file paths for a raw image
pub fn get_segment_paths(path: &str) -> Result<Vec<PathBuf>, ContainerError> {
    let (segments, _) = discover_segments(path)?;
    Ok(segments)
}

/// Extract raw image to a single file (useful for reassembling multi-segment)
pub fn extract(path: &str, output_path: &str) -> Result<(), ContainerError> {
    extract_with_progress(path, output_path, |_, _| {})
}

/// Extract raw image with progress callback
#[instrument(skip(progress_callback))]
pub fn extract_with_progress<F>(
    path: &str,
    output_path: &str,
    mut progress_callback: F,
) -> Result<(), ContainerError>
where
    F: FnMut(u64, u64),
{
    use std::io::Write;

    debug!(path, output_path, "Extracting raw image");

    let mut handle = RawHandle::open(path)?;
    let total_size = handle.total_size();
    let mut output =
        File::create(output_path).map_err(|e| format!("Failed to create output file: {}", e))?;

    let mut buf = vec![0u8; BUFFER_SIZE];
    let mut bytes_written = 0u64;
    let mut last_report = 0u64;
    let report_interval = total_size / 100; // Report every 1%

    loop {
        let bytes_read = handle.read(&mut buf)?;
        if bytes_read == 0 {
            break;
        }
        output
            .write_all(&buf[..bytes_read])
            .map_err(|e| format!("Write failed: {}", e))?;

        bytes_written += bytes_read as u64;

        // Report progress at intervals
        if bytes_written - last_report >= report_interval || bytes_written == total_size {
            progress_callback(bytes_written, total_size);
            last_report = bytes_written;
        }
    }

    // Final progress report
    progress_callback(total_size, total_size);
    debug!(bytes_written, "Raw image extraction complete");

    Ok(())
}

// =============================================================================
// Metadata Export Functions
// =============================================================================

/// Export raw image metadata as JSON
#[instrument]
pub fn export_metadata_json(path: &str) -> Result<String, ContainerError> {
    debug!(path, "Exporting raw image metadata as JSON");

    let info = info(path)?;
    let stats = get_stats(path)?;

    #[derive(Serialize)]
    struct RawMetadata {
        format: String,
        segment_count: u32,
        total_size: u64,
        total_size_formatted: String,
        segments: Vec<SegmentDetail>,
        statistics: SegmentStatistics,
    }

    #[derive(Serialize)]
    struct SegmentDetail {
        index: usize,
        name: String,
        size: u64,
        size_formatted: String,
    }

    #[derive(Serialize)]
    struct SegmentStatistics {
        largest_segment: u64,
        smallest_segment: u64,
        average_segment_size: u64,
        uniform_segments: bool,
    }

    let segments: Vec<SegmentDetail> = info
        .segment_names
        .iter()
        .zip(info.segment_sizes.iter())
        .enumerate()
        .map(|(i, (name, &size))| SegmentDetail {
            index: i + 1,
            name: name.clone(),
            size,
            size_formatted: ffx_common::format_size(size),
        })
        .collect();

    let metadata = RawMetadata {
        format: "RAW".to_string(),
        segment_count: info.segment_count,
        total_size: info.total_size,
        total_size_formatted: stats.total_size_formatted,
        segments,
        statistics: SegmentStatistics {
            largest_segment: stats.largest_segment,
            smallest_segment: stats.smallest_segment,
            average_segment_size: stats.average_segment_size,
            uniform_segments: stats.uniform_segments,
        },
    };

    serde_json::to_string_pretty(&metadata).map_err(|e| {
        ContainerError::SerializationError(format!("Failed to serialize metadata: {}", e))
    })
}

/// Export raw image metadata as CSV
#[instrument]
pub fn export_metadata_csv(path: &str) -> Result<String, ContainerError> {
    debug!(path, "Exporting raw image metadata as CSV");

    let info = info(path)?;
    let stats = get_stats(path)?;

    let mut csv = String::new();

    // Header section
    csv.push_str("# Raw Image Metadata\n");
    csv.push_str("Format,RAW\n");
    csv.push_str(&format!("Total Size,{}\n", info.total_size));
    csv.push_str(&format!(
        "Total Size (Formatted),\"{}\"\n",
        stats.total_size_formatted
    ));
    csv.push_str(&format!("Segment Count,{}\n", info.segment_count));
    csv.push_str(&format!("Largest Segment,{}\n", stats.largest_segment));
    csv.push_str(&format!("Smallest Segment,{}\n", stats.smallest_segment));
    csv.push_str(&format!(
        "Average Segment Size,{}\n",
        stats.average_segment_size
    ));
    csv.push_str(&format!("Uniform Segments,{}\n", stats.uniform_segments));
    csv.push('\n');

    // Segment details
    csv.push_str("# Segment Details\n");
    csv.push_str("Index,Name,Size,Size (Formatted)\n");

    for (i, (name, &size)) in info
        .segment_names
        .iter()
        .zip(info.segment_sizes.iter())
        .enumerate()
    {
        csv.push_str(&format!(
            "{},\"{}\",{},\"{}\"\n",
            i + 1,
            name,
            size,
            ffx_common::format_size(size)
        ));
    }

    Ok(csv)
}

// =============================================================================
// Helper Functions
// =============================================================================

/// Discover all segments for a raw image - uses common segment discovery
fn discover_segments(path: &str) -> Result<(Vec<std::path::PathBuf>, Vec<u64>), ContainerError> {
    trace!(path, "Discovering raw image segments");
    discover_numbered_segments(path).map_err(ContainerError::IoError)
}

fn ensure_verified_byte_count(
    algorithm: &str,
    bytes_hashed: u64,
    expected_size: u64,
) -> Result<(), ContainerError> {
    if bytes_hashed != expected_size {
        return Err(ContainerError::VerificationError(format!(
            "RAW {algorithm} verification read {bytes_hashed} bytes, expected {expected_size}"
        )));
    }
    Ok(())
}

fn format_xxh3_digest128(digest: u128) -> String {
    format!("{digest:032x}")
}

// =============================================================================
// Virtual Filesystem Implementation
// =============================================================================

pub mod vfs;

// Re-export VFS
pub use vfs::RawVfs;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_is_raw() {
        assert!(is_raw("/path/to/image.dd").unwrap());
        assert!(is_raw("/path/to/image.raw").unwrap());
        assert!(is_raw("/path/to/image.img").unwrap());
        assert!(is_raw("/path/to/image.001").unwrap());
        assert!(is_raw("/path/to/image.002").unwrap());
        assert!(!is_raw("/path/to/image.e01").unwrap());
        assert!(!is_raw("/path/to/image.ad1").unwrap());
    }

    #[test]
    fn split_image_verification_requires_all_parts_and_hashes_them_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("disk.001");
        let middle = dir.path().join("disk.002");
        let last = dir.path().join("disk.003");
        let whole = dir.path().join("whole.dd");
        std::fs::write(&first, b"abc").unwrap();
        std::fs::write(&last, b"ghi").unwrap();
        std::fs::write(&whole, b"abcdefghi").unwrap();

        let algorithms = ["sha256", "blake3", "xxh3"];
        for algorithm in algorithms {
            let err = verify(first.to_str().unwrap(), algorithm).unwrap_err();
            assert!(err.to_string().contains("disk.002"), "{err}");
        }
        std::fs::write(&middle, b"def").unwrap();
        for algorithm in algorithms {
            assert_eq!(
                verify(last.to_str().unwrap(), algorithm).unwrap(),
                verify(whole.to_str().unwrap(), algorithm).unwrap()
            );
        }
    }

    #[test]
    fn test_verify_pipelined_rejects_short_read() {
        let path = write_raw_fixture(b"short raw fixture");
        let err = verify_pipelined(vec![path], "sha256", 1024, |_, _| {}).unwrap_err();

        assert!(
            err.to_string().contains("verification read"),
            "unexpected error: {}",
            err
        );
    }

    #[test]
    fn test_verify_blake3_rejects_short_read() {
        let path = write_raw_fixture(b"short raw fixture");
        let err = verify_blake3_optimized(&[path], 1024, |_, _| {}).unwrap_err();

        assert!(
            err.to_string().contains("verification read"),
            "unexpected error: {}",
            err
        );
    }

    #[test]
    fn test_verify_xxh3_rejects_short_read() {
        let path = write_raw_fixture(b"short raw fixture");
        let err = verify_xxh3_optimized(&[path], 1024, |_, _| {}).unwrap_err();

        assert!(
            err.to_string().contains("verification read"),
            "unexpected error: {}",
            err
        );
    }

    #[test]
    fn test_format_xxh3_digest128_preserves_leading_zeroes() {
        let formatted = format_xxh3_digest128(0x1);
        assert_eq!(formatted, "00000000000000000000000000000001");
        assert_eq!(formatted.len(), 32);
    }

    fn write_raw_fixture(data: &[u8]) -> std::path::PathBuf {
        let file = tempfile::NamedTempFile::new().unwrap();
        let (_handle, path) = file.keep().unwrap();
        let mut output = File::create(&path).unwrap();
        output.write_all(data).unwrap();
        path
    }
}
