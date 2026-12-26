// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use serde::{Deserialize, Serialize};

/// Progress event for copy/export operations
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyProgress {
    /// Operation ID
    pub operation_id: String,
    /// Current file being copied
    pub current_file: String,
    /// Current file index (1-based)
    pub current_index: usize,
    /// Total number of files
    pub total_files: usize,
    /// Bytes copied for current file
    pub current_file_bytes: u64,
    /// Total bytes for current file
    pub current_file_total: u64,
    /// Total bytes copied across all files
    pub total_bytes_copied: u64,
    /// Total bytes to copy
    pub total_bytes: u64,
    /// Progress percentage (0-100)
    pub percent: f64,
    /// Current operation status
    pub status: String,
    /// Copy speed in bytes per second
    pub speed_bps: u64,
    /// Current phase: "copying", "hashing", "verifying", "complete"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// Bytes hashed so far (for hashing phase)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash_bytes_processed: Option<u64>,
    /// Total bytes to hash (for hashing phase)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash_bytes_total: Option<u64>,
}

/// Copy operation options
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyOptions {
    /// Compute SHA-256 hashes for all files
    #[serde(default)]
    pub compute_hashes: bool,
    /// Verify copied files match source hashes
    #[serde(default)]
    pub verify_after_copy: bool,
    /// Compare against known hashes (from hash cache/database)
    #[serde(default)]
    pub verify_against_known: bool,
    /// Generate JSON manifest file
    #[serde(default)]
    pub generate_json_manifest: bool,
    /// Generate TXT report file
    #[serde(default)]
    pub generate_txt_report: bool,
    /// Preserve file timestamps
    #[serde(default = "default_true")]
    pub preserve_timestamps: bool,
    /// Overwrite existing files
    #[serde(default)]
    pub overwrite: bool,
    /// Create parent directories
    #[serde(default = "default_true")]
    pub create_dirs: bool,
    /// Export name (for manifest/report filenames)
    #[serde(default)]
    pub export_name: Option<String>,
}

fn default_true() -> bool {
    true
}

impl Default for CopyOptions {
    fn default() -> Self {
        Self {
            compute_hashes: false,
            verify_after_copy: false,
            verify_against_known: false,
            generate_json_manifest: false,
            generate_txt_report: false,
            preserve_timestamps: true,
            overwrite: false,
            create_dirs: true,
            export_name: None,
        }
    }
}

/// Export metadata for forensic exports
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportMetadata {
    /// Source path
    pub source_path: String,
    /// Destination path
    pub destination_path: String,
    /// File size in bytes
    pub size: u64,
    /// SHA-256 hash of the file (if computed)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Original modified time (Unix timestamp)
    pub modified_time: u64,
    /// Export timestamp (Unix timestamp)
    pub export_time: u64,
    /// Whether copy verification passed (destination matches source hash)
    pub copy_verified: bool,
    /// Known hash from database/cache (if available)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_hash: Option<String>,
    /// Whether file matches known hash
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matches_known: Option<bool>,
    /// Known hash source (e.g., "hash_cache", "database", "companion_log")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_hash_source: Option<String>,
}

/// Result of a copy/export operation
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyResult {
    /// Unique operation ID for this export (e.g., "export-1719842300000")
    pub operation_id: String,
    /// Number of files copied successfully
    pub files_copied: usize,
    /// Number of files failed
    pub files_failed: usize,
    /// Total bytes copied
    pub bytes_copied: u64,
    /// Duration in milliseconds
    pub duration_ms: u64,
    /// Average speed in bytes per second
    pub avg_speed_bps: u64,
    /// Failed file paths with error messages
    pub failures: Vec<(String, String)>,
    /// Export metadata (when compute_hashes is enabled)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Vec<ExportMetadata>>,
    /// Path to JSON manifest file (if generated)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub json_manifest_path: Option<String>,
    /// Path to TXT report file (if generated)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub txt_report_path: Option<String>,
    /// Number of files that match known hashes
    pub files_verified_known: usize,
    /// Number of files that don't match known hashes
    pub files_mismatch_known: usize,
}
