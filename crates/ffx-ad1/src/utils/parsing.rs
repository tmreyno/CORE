// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! # AD1 Format Parsing Utilities
//!
//! ## Section Brief
//! Parsing functions for AD1 container format:
//!
//! ### Header Parsing
//! - `read_segment_header()` - Read segment header from file
//! - `read_logical_header()` - Read logical header from file
//! - `copy_into_array()` - Copy string into fixed-size byte array
//!
//! ### Input Validation
//! - `validate_ad1()` - Validate file exists and is readable
//! - `validate_format()` - Convenience wrapper (no segment check)
//!
//! ### Metadata Extraction
//! - `find_hash()` - Find hash in metadata by type
//! - `find_sha256_hash()` - Find SHA256 hash in metadata
//! - `find_timestamp()` - Find timestamp in metadata
//! - `extract_attributes()` - Extract file attributes from metadata
//! - `parse_volume_info()` - Parse volume information
//! - `parse_companion_log()` - Parse companion log (delegates to shared)
//!
//! ### Timestamp Parsing
//! - `parse_timestamp()` - Parse AD1 timestamp string to FileTime

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use chrono::{Local, NaiveDateTime, TimeZone};
use filetime::FileTime;

use crate::types::*;
use ffx_common::binary::{read_string_at, read_u32_at, read_u64_at};
// Companion log finder is injected from the app layer
// use crate::containers::companion::find_companion_log as find_shared_companion_log;
use ffx_errors::ContainerError;

use super::bytes_to_string;

// =============================================================================
// Header Parsing
// =============================================================================

/// Read segment header from file
pub(crate) fn read_segment_header(file: &mut File) -> Result<SegmentHeader, ContainerError> {
    file.seek(SeekFrom::Start(0))
        .map_err(|e| ContainerError::IoError(format!("Failed to seek segment header: {e}")))?;
    let mut signature = [0u8; 16];
    file.read_exact(&mut signature)
        .map_err(|e| ContainerError::IoError(format!("Failed to read segment signature: {e}")))?;
    if &signature[..15] != AD1_SIGNATURE {
        return Err(ContainerError::InvalidFormat(
            "File is not of AD1 format".to_string(),
        ));
    }

    Ok(SegmentHeader {
        signature,
        segment_index: read_u32_at(file, 0x18)?,
        segment_number: read_u32_at(file, 0x1c)?,
        fragments_size: read_u32_at(file, 0x22)?,
        header_size: read_u32_at(file, 0x28)?,
    })
}

/// Read logical header from file
pub(crate) fn read_logical_header(file: &mut File) -> Result<LogicalHeader, ContainerError> {
    let signature = read_string_at(file, AD1_LOGICAL_MARGIN, 15)?;
    let image_version = read_u32_at(file, 0x210)?;
    let zlib_chunk_size = read_u32_at(file, 0x218)?;
    let logical_metadata_addr = read_u64_at(file, 0x21c)?;
    let first_item_addr = read_u64_at(file, 0x224)?;
    let data_source_name_length = read_u32_at(file, 0x22c)?;
    let ad_signature = read_string_at(file, 0x230, 3)?;
    let data_source_name_addr = read_u64_at(file, 0x234)?;
    let attrguid_footer_addr = read_u64_at(file, 0x23c)?;
    let locsguid_footer_addr = read_u64_at(file, 0x24c)?;
    let data_source_name = read_string_at(file, 0x25c, data_source_name_length as usize)?;

    Ok(LogicalHeader {
        signature: copy_into_array(&signature, 16)?,
        image_version,
        zlib_chunk_size,
        logical_metadata_addr,
        first_item_addr,
        data_source_name_length,
        ad_signature: copy_into_array(&ad_signature, 4)?,
        data_source_name_addr,
        attrguid_footer_addr,
        locsguid_footer_addr,
        data_source_name,
    })
}

/// Copy string into fixed-size byte array
pub fn copy_into_array<const N: usize>(
    value: &str,
    max_len: usize,
) -> Result<[u8; N], ContainerError> {
    let mut buf = [0u8; N];
    let bytes = value.as_bytes();
    let len = bytes.len().min(max_len).min(N);
    buf[..len].copy_from_slice(&bytes[..len]);
    Ok(buf)
}

// =============================================================================
// Input Validation
// =============================================================================

/// Validate AD1 file format
///
/// # Arguments
/// * `path` - Path to the AD1 file
/// * `check_segments` - If true, verify all segment files exist (strict mode)
///
/// # Returns
/// Ok(()) if valid, Err with description if invalid
pub fn validate_ad1(path: &str, check_segments: bool) -> Result<(), ContainerError> {
    let path_obj = Path::new(path);
    if !path_obj.exists() {
        return Err(ContainerError::FileNotFound(path.to_string()));
    }

    let mut file = File::open(path_obj)
        .map_err(|e| ContainerError::IoError(format!("Failed to open input file: {e}")))?;
    let mut signature = [0u8; 16];
    file.read_exact(&mut signature)
        .map_err(|e| ContainerError::IoError(format!("Failed to read file signature: {e}")))?;
    if signature.starts_with(b"ADCRYPT\0") {
        return Err(ContainerError::InvalidFormat(
            "Encrypted AD1. Open a decrypted working copy with all segments. Keep the original acquisition and log unchanged.".into(),
        ));
    }
    if &signature[..15] != AD1_SIGNATURE {
        return Err(ContainerError::InvalidFormat(
            "File is not an AD1 segmented image".to_string(),
        ));
    }

    let segment_count = read_u32_at(&mut file, 0x1c)?;
    if segment_count == 0 || segment_count > 65535 {
        return Err(ContainerError::InvalidFormat(
            "Invalid AD1 segment count".to_string(),
        ));
    }

    if check_segments {
        for index in 1..=segment_count {
            let segment_path = ffx_common::segments::build_ad1_segment_path(path, index);
            if !Path::new(&segment_path).exists() {
                return Err(ContainerError::SegmentError(format!(
                    "Missing AD1 segment: {segment_path}"
                )));
            }
        }
    }

    Ok(())
}

/// Validate AD1 file format (does not check segments)
/// Convenience wrapper for `validate_ad1(path, false)`
#[inline]
#[allow(dead_code)]
pub fn validate_format(path: &str) -> Result<(), ContainerError> {
    validate_ad1(path, false)
}

// =============================================================================
// Timestamp Parsing
// =============================================================================

/// Parse AD1 timestamp string to FileTime
/// AD1 timestamps are in format: %Y%m%dT%H%M%S (e.g., "20240115T143022")
pub fn parse_timestamp(value: &str) -> Option<FileTime> {
    let parsed = parse_ad1_timestamp(value)?;
    let local = Local
        .from_local_datetime(&parsed)
        .single()
        .unwrap_or_else(|| Local.from_utc_datetime(&parsed));
    Some(FileTime::from_unix_time(local.timestamp(), 0))
}

/// Parse AD1 timestamp string to NaiveDateTime
/// Core parsing logic used by both FileTime and ISO conversions
fn parse_ad1_timestamp(value: &str) -> Option<NaiveDateTime> {
    let trimmed = value.trim_matches('\0').trim();
    if trimmed.len() < 15 {
        return None;
    }
    NaiveDateTime::parse_from_str(trimmed, "%Y%m%dT%H%M%S").ok()
}

/// Parse AD1 timestamp to ISO 8601 format
/// Uses shared parsing logic from parse_ad1_timestamp
fn parse_timestamp_to_iso(value: &str) -> Option<String> {
    let parsed = parse_ad1_timestamp(value)?;
    Some(parsed.format("%Y-%m-%dT%H:%M:%S").to_string())
}

// =============================================================================
// Metadata Extraction
// =============================================================================

/// Both raw digest bytes and printable hex occur in AD1 metadata.
/// Do not discard non-hex bytes or truncate a longer digest to fit.
pub(crate) fn decode_digest(data: &[u8], key: u32) -> Option<String> {
    let size = match key {
        MD5_HASH => 16,
        SHA1_HASH => 20,
        SHA256_HASH => 32,
        _ => return None,
    };
    if data.len() == size {
        return Some(hex::encode(data));
    }
    let text = std::str::from_utf8(data)
        .ok()?
        .trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace());
    (text.len() == size * 2 && text.bytes().all(|c| c.is_ascii_hexdigit()))
        .then(|| text.to_ascii_lowercase())
}

pub(crate) fn find_hash(metadata: &[Metadata], key: u32) -> Option<String> {
    metadata
        .iter()
        .filter(|m| m.category == HASH_INFO && m.key == key)
        .find_map(|m| decode_digest(&m.data, key))
}

pub(crate) fn find_sha256_hash(metadata: &[Metadata]) -> Option<String> {
    find_hash(metadata, SHA256_HASH)
}

/// Extract timestamp from metadata by key
pub(crate) fn find_timestamp(metadata: &[Metadata], key: u32) -> Option<String> {
    metadata
        .iter()
        .find(|meta| meta.category == TIMESTAMP && meta.key == key)
        .and_then(|meta| {
            let value = bytes_to_string(&meta.data, true);
            parse_timestamp_to_iso(&value)
        })
}

/// Extract file attributes from metadata
pub(crate) fn extract_attributes(metadata: &[Metadata]) -> Option<Vec<String>> {
    let mut attrs = Vec::new();

    for meta in metadata {
        if meta.category != ATTRIBUTES {
            continue;
        }
        // Check attribute flags
        let attr_name = match meta.key {
            READONLY => Some("readonly"),
            HIDDEN => Some("hidden"),
            SYSTEM => Some("system"),
            ARCHIVE => Some("archive"),
            ENCRYPTED => Some("encrypted"),
            COMPRESSED => Some("compressed"),
            _ => None,
        };

        if let Some(name) = attr_name {
            // Check if the attribute value indicates true (non-zero)
            if !meta.data.is_empty() && meta.data.iter().any(|&b| b != 0) {
                attrs.push(name.to_string());
            }
        }
    }

    if attrs.is_empty() {
        None
    } else {
        Some(attrs)
    }
}

// =============================================================================
// Volume & Companion Log Parsing
// =============================================================================

/// Parse volume info from AD1 header region
pub fn parse_volume_info(file: &mut File) -> Option<VolumeInfo> {
    // Volume info is typically at offset 0x2A0+ in the logical header
    // Format: "C:\:NONAME [NTFS]" followed by OS info like "Windows XP (NTFS 3.1)"

    let mut info = VolumeInfo::default();

    // Read volume label region (around 0x2A0-0x2C0)
    if let Ok(volume_str) = read_string_at(file, 0x2A8, 64) {
        let volume_trimmed = volume_str.trim_matches(char::from(0)).trim();
        if !volume_trimmed.is_empty() && volume_trimmed.contains(':') {
            // Parse "C:\:NONAME [NTFS]" format
            if let Some(bracket_start) = volume_trimmed.find('[') {
                if let Some(bracket_end) = volume_trimmed.find(']') {
                    info.filesystem =
                        Some(volume_trimmed[bracket_start + 1..bracket_end].to_string());
                }
                info.volume_label = Some(volume_trimmed[..bracket_start].trim().to_string());
            } else {
                info.volume_label = Some(volume_trimmed.to_string());
            }
        }
    }

    // Read OS info region (around 0x370-0x3A0)
    if let Ok(os_str) = read_string_at(file, 0x370, 64) {
        let os_trimmed = os_str.trim_matches(char::from(0)).trim();
        if !os_trimmed.is_empty()
            && (os_trimmed.contains("Windows")
                || os_trimmed.contains("NTFS")
                || os_trimmed.contains("Linux"))
        {
            info.os_info = Some(os_trimmed.to_string());
        }
    }

    // Read block size (typically at 0x2E8)
    if let Ok(block_size_str) = read_string_at(file, 0x2E8, 8) {
        let block_trimmed = block_size_str.trim_matches(char::from(0)).trim();
        if let Ok(block_size) = block_trimmed.parse::<u32>() {
            if block_size > 0 && block_size <= 65536 {
                info.block_size = Some(block_size);
            }
        }
    }

    // Only return if we found something useful
    if info.volume_label.is_some() || info.filesystem.is_some() || info.os_info.is_some() {
        Some(info)
    } else {
        None
    }
}

/// Standalone verification has no application-level finder. Only read
/// sidecars explicitly associated with this segment, never embedded file hashes.
pub fn parse_companion_log(ad1_path: &str) -> Option<CompanionLogInfo> {
    let file = ["txt", "log"]
        .into_iter()
        .find_map(|ext| File::open(format!("{ad1_path}.{ext}")).ok())?;
    const LIMIT: u64 = 4 * 1024 * 1024;
    let mut content = String::new();
    if file.take(LIMIT + 1).read_to_string(&mut content).ok()? as u64 > LIMIT {
        return None;
    }
    let mut info = CompanionLogInfo::default();
    let mut notes = Vec::new();
    let mut omissions = false;
    let mut segments = false;
    for line in content.lines().map(str::trim) {
        if line.eq_ignore_ascii_case("[Files Unable to be Added]") {
            omissions = true;
            continue;
        }
        if line.is_empty() || line.starts_with('[') {
            omissions = false;
            segments = false;
        }
        if omissions {
            info.omitted_count += 1;
            if info.omitted_examples.len() < 5 {
                info.omitted_examples.push(line.chars().take(256).collect());
            }
            continue;
        }
        if line.eq_ignore_ascii_case("Segment list:") {
            segments = true;
            continue;
        }
        if segments {
            if line.rsplit_once('.').is_some_and(|(_, ext)| {
                ext.to_ascii_lowercase()
                    .strip_prefix("ad")
                    .is_some_and(|number| number.parse::<u32>().is_ok_and(|n| n > 0))
            }) {
                *info.logged_segments.get_or_insert(0) += 1;
                continue;
            }
            segments = false;
        }
        // FTK repeats the checksums with a verification suffix in the
        // readback section. Keep the original acquisition values.
        if line
            .trim()
            .eq_ignore_ascii_case("Image Verification Results:")
        {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            parse_companion_field(
                &mut info,
                &key.trim().to_ascii_lowercase(),
                value.trim(),
                &mut notes,
            );
        }
    }
    for (digest, size) in [
        (&mut info.md5_hash, 32),
        (&mut info.sha1_hash, 40),
        (&mut info.sha256_hash, 64),
    ] {
        if digest
            .as_ref()
            .is_some_and(|v| v.len() != size || !v.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            *digest = None;
        }
    }
    if !notes.is_empty() {
        info.notes = Some(notes.join("\n"));
    }
    Some(info)
}

/// Shared companion log info (matches containers::companion::CompanionLogInfo fields)
#[derive(Debug, Default)]
pub struct SharedCompanionInfo {
    pub case_number: Option<String>,
    pub evidence_number: Option<String>,
    pub examiner: Option<String>,
    pub notes: Option<String>,
    pub acquisition_started: Option<String>,
    pub unique_description: Option<String>,
    pub created_by: Option<String>,
    pub stored_hashes: Vec<SharedStoredHash>,
}

/// Stored hash from companion log
#[derive(Debug)]
pub struct SharedStoredHash {
    pub algorithm: String,
    pub hash: String,
}

/// Parse companion log with an optional external finder function.
pub fn parse_companion_log_with_finder<F>(
    ad1_path: &str,
    finder: Option<F>,
) -> Option<CompanionLogInfo>
where
    F: Fn(&str) -> Option<SharedCompanionInfo>,
{
    // Use provided companion log finder
    let finder = finder?;
    let shared_info = finder(ad1_path)?;

    // Convert from shared CompanionLogInfo to AD1-specific format
    // The shared struct has more fields; we extract what AD1 needs
    let mut info = CompanionLogInfo {
        case_number: shared_info.case_number,
        evidence_number: shared_info.evidence_number,
        examiner: shared_info.examiner,
        notes: shared_info.notes,
        md5_hash: None,
        sha1_hash: None,
        sha256_hash: None,
        acquisition_date: shared_info.acquisition_started,
        source_device: shared_info.unique_description,
        source_path: None,
        acquisition_tool: shared_info.created_by,
        total_items: None,
        total_size: None,
        acquisition_method: None,
        organization: None,
        ..Default::default()
    };
    if let Some(details) = parse_companion_log(ad1_path) {
        info.omitted_count = details.omitted_count;
        info.omitted_examples = details.omitted_examples;
        info.logged_segments = details.logged_segments;
    }

    // Extract hashes from stored_hashes Vec
    for hash in &shared_info.stored_hashes {
        let algo_lower = hash.algorithm.to_lowercase();
        if algo_lower.contains("md5") {
            info.md5_hash = Some(hash.hash.clone());
        } else if algo_lower.contains("sha1") || algo_lower.contains("sha-1") {
            info.sha1_hash = Some(hash.hash.clone());
        } else if algo_lower.contains("sha256") || algo_lower.contains("sha-256") {
            info.sha256_hash = Some(hash.hash.clone());
        }
    }

    Some(info)
}

/// Parse a single field from companion log into CompanionLogInfo
fn parse_companion_field(
    info: &mut CompanionLogInfo,
    key: &str,
    value: &str,
    notes_lines: &mut Vec<String>,
) {
    match key {
        // Case identification
        "case number" | "case" | "case #" | "case no" | "case_number" | "casenumber" => {
            info.case_number = Some(value.to_string());
        }
        "evidence number" | "evidence" | "evidence #" | "evidence no" | "evidence_number"
        | "item" | "item number" | "item #" | "exhibit" => {
            info.evidence_number = Some(value.to_string());
        }
        "examiner name" | "examiner" | "analyst" | "investigator" | "operator" => {
            info.examiner = Some(value.to_string());
        }
        "organization" | "agency" | "department" | "company" => {
            info.organization = Some(value.to_string());
        }

        // Hash values
        "md5" | "md5 hash" | "md5 checksum" | "md5_hash" => {
            info.md5_hash = Some(value.to_lowercase());
        }
        "sha1" | "sha1 hash" | "sha-1" | "sha1 checksum" | "sha1_hash" => {
            info.sha1_hash = Some(value.to_lowercase());
        }
        "sha256" | "sha256 hash" | "sha-256" | "sha256 checksum" | "sha256_hash" => {
            info.sha256_hash = Some(value.to_lowercase());
        }

        // Acquisition details
        "acquisition date" | "acquired" | "date" | "acquisition_date" | "created"
        | "start time" | "acquisition time" => {
            info.acquisition_date = Some(value.to_string());
        }
        "source" | "source device" | "device" | "source_device" | "media" | "source media"
        | "drive" => {
            info.source_device = Some(value.to_string());
        }
        "source path" | "path" | "source_path" | "location" | "source location" => {
            info.source_path = Some(value.to_string());
        }
        "acquisition tool" | "tool" | "acquisition_tool" | "software" | "program" | "ftk"
        | "ftk imager" | "encase" | "axiom" => {
            info.acquisition_tool = Some(value.to_string());
        }
        "acquisition method" | "method" | "acquisition_method" | "type" | "image type" => {
            info.acquisition_method = Some(value.to_string());
        }

        // Notes and description
        "notes" | "description" | "comments" | "remarks" if !value.is_empty() => {
            notes_lines.push(value.to_string());
        }
        _ => {}
    }
}

/// Extract hex hash from a line
/// NOTE: Kept for reference but no longer used - shared parser handles this
#[allow(dead_code)]
fn extract_hash(line: &str, expected_len: usize) -> Option<String> {
    // Find consecutive hex string of expected length
    let mut hex_chars = String::new();
    let mut found_start = false;

    for c in line.chars() {
        if c.is_ascii_hexdigit() {
            hex_chars.push(c);
            found_start = true;
        } else if found_start && hex_chars.len() >= expected_len {
            // We have enough, stop
            break;
        } else if found_start && !hex_chars.is_empty() {
            // Reset if we hit a non-hex char before getting enough
            if hex_chars.len() < expected_len {
                hex_chars.clear();
                found_start = false;
            }
        }
    }

    if hex_chars.len() >= expected_len {
        Some(hex_chars[..expected_len].to_lowercase())
    } else {
        None
    }
}

/// Extract a number from a line (for item counts)
/// NOTE: Kept for reference but no longer used - shared parser handles this
#[allow(dead_code)]
fn extract_number(line: &str) -> Option<u64> {
    // Find first number in the line (ignoring common non-count numbers)
    let digits: String = line
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == ',')
        .filter(|c| c.is_ascii_digit())
        .collect();

    if digits.is_empty() {
        return None;
    }

    digits.parse().ok()
}

/// Extract size value from a line (handles KB, MB, GB suffixes)
/// NOTE: Kept for reference but no longer used - shared parser handles this
#[allow(dead_code)]
fn extract_size(line: &str) -> Option<u64> {
    // Look for patterns like "1.5 GB", "1024 MB", "1,024,000 bytes"
    let line_lower = line.to_lowercase();

    // Find numeric value (including decimals and commas)
    let num_str: String = line
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .filter(|c| *c != ',')
        .collect();

    let num: f64 = num_str.parse().ok()?;

    // Determine multiplier based on suffix
    let multiplier = if line_lower.contains("tb") || line_lower.contains("terabyte") {
        1_099_511_627_776u64
    } else if line_lower.contains("gb") || line_lower.contains("gigabyte") {
        1_073_741_824u64
    } else if line_lower.contains("mb") || line_lower.contains("megabyte") {
        1_048_576u64
    } else if line_lower.contains("kb") || line_lower.contains("kilobyte") {
        1_024u64
    } else {
        1u64 // bytes
    };

    Some((num * multiplier as f64) as u64)
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    #[test]
    fn reads_binary_and_text_digests_without_truncation() {
        for (key, size) in [(MD5_HASH, 16), (SHA1_HASH, 20), (SHA256_HASH, 32)] {
            let bytes = vec![0xab; size];
            let expected = hex::encode(&bytes);
            assert_eq!(decode_digest(&bytes, key).unwrap(), expected);
            let text = format!("{}\0", expected.to_uppercase());
            assert_eq!(decode_digest(text.as_bytes(), key).unwrap(), expected);
            assert!(decode_digest(&bytes[..size - 1], key).is_none());
            assert!(decode_digest(format!("{}!", expected).as_bytes(), key).is_none());
        }
    }

    use super::*;

    #[test]
    fn test_copy_into_array() {
        let result: [u8; 4] = copy_into_array("test", 4).unwrap();
        assert_eq!(&result, b"test");

        let result: [u8; 8] = copy_into_array("hi", 8).unwrap();
        assert_eq!(&result[..2], b"hi");
        assert_eq!(&result[2..], &[0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn test_extract_hash_md5() {
        // Standard MD5 hash line
        let hash = extract_hash("MD5: d41d8cd98f00b204e9800998ecf8427e", 32);
        assert_eq!(hash, Some("d41d8cd98f00b204e9800998ecf8427e".to_string()));

        // Hash without label
        let hash = extract_hash("d41d8cd98f00b204e9800998ecf8427e", 32);
        assert_eq!(hash, Some("d41d8cd98f00b204e9800998ecf8427e".to_string()));

        // Hash with spaces
        let hash = extract_hash("MD5 Hash: D41D8CD98F00B204E9800998ECF8427E", 32);
        assert_eq!(hash, Some("d41d8cd98f00b204e9800998ecf8427e".to_string()));

        // Too short
        let hash = extract_hash("MD5: d41d8cd98f", 32);
        assert_eq!(hash, None);
    }

    #[test]
    fn test_extract_hash_sha1() {
        // Standard SHA1 hash line
        let hash = extract_hash("SHA1: da39a3ee5e6b4b0d3255bfef95601890afd80709", 40);
        assert_eq!(
            hash,
            Some("da39a3ee5e6b4b0d3255bfef95601890afd80709".to_string())
        );

        // SHA-1 format
        let hash = extract_hash("SHA-1: DA39A3EE5E6B4B0D3255BFEF95601890AFD80709", 40);
        assert_eq!(
            hash,
            Some("da39a3ee5e6b4b0d3255bfef95601890afd80709".to_string())
        );
    }

    #[test]
    fn test_extract_hash_sha256() {
        // Standard SHA256 hash line
        let hash = extract_hash(
            "SHA256: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            64,
        );
        assert_eq!(
            hash,
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_string())
        );
    }

    #[test]
    fn test_extract_number() {
        assert_eq!(extract_number("Total items: 1234"), Some(1234));
        assert_eq!(extract_number("Count: 1,000,000"), Some(1000000));
        assert_eq!(extract_number("Files processed: 42 files"), Some(42));
        assert_eq!(extract_number("No numbers here"), None);
    }

    #[test]
    fn test_extract_size() {
        // Various size formats
        assert_eq!(extract_size("Size: 1024 bytes"), Some(1024));
        assert_eq!(extract_size("Total: 1 KB"), Some(1024));
        assert_eq!(extract_size("Size: 1.5 MB"), Some(1572864)); // 1.5 * 1024 * 1024
        assert_eq!(extract_size("Total: 2 GB"), Some(2147483648));
        assert_eq!(extract_size("Size: 1,000 KB"), Some(1024000));
    }

    #[test]
    fn ftk_acquisition_omissions_survive_successful_verification() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("image.ad1");
        let log = "[Files Unable to be Added]\r\n System Volume Information\r\n[Computed Hashes]\r\n MD5 checksum: 3210584c509bd09a318247f2ab9637ec\r\n Segment list:\r\n  F:\\image.AD1\r\n  F:\\image.ad10\r\n COMPUTED HASH : 1234\r\nImage Verification Results:\r\n MD5 checksum: 3210584c509bd09a318247f2ab9637ec : verified";
        std::fs::write(path.with_extension("ad1.txt"), log).unwrap();
        let info = parse_companion_log(path.to_str().unwrap()).unwrap();
        assert_eq!(info.omitted_count, 1);
        assert_eq!(info.omitted_examples, ["System Volume Information"]);
        assert_eq!(info.logged_segments, Some(2));
        assert_eq!(
            info.md5_hash.as_deref(),
            Some("3210584c509bd09a318247f2ab9637ec")
        );
    }

    #[test]
    fn test_parse_companion_field() {
        let mut info = CompanionLogInfo::default();
        let mut notes = Vec::new();

        // Test case number variations
        parse_companion_field(&mut info, "case number", "CASE-001", &mut notes);
        assert_eq!(info.case_number, Some("CASE-001".to_string()));

        // Test examiner variations
        let mut info2 = CompanionLogInfo::default();
        parse_companion_field(&mut info2, "analyst", "John Doe", &mut notes);
        assert_eq!(info2.examiner, Some("John Doe".to_string()));

        // Test hash fields
        let mut info3 = CompanionLogInfo::default();
        parse_companion_field(&mut info3, "sha256 hash", "abc123", &mut notes);
        assert_eq!(info3.sha256_hash, Some("abc123".to_string()));

        // Test source device
        let mut info4 = CompanionLogInfo::default();
        parse_companion_field(&mut info4, "source media", "USB Drive", &mut notes);
        assert_eq!(info4.source_device, Some("USB Drive".to_string()));
    }

    #[test]
    fn test_parse_timestamp_to_iso() {
        // Valid AD1 timestamp format
        let result = parse_timestamp_to_iso("20240115T143022");
        assert_eq!(result, Some("2024-01-15T14:30:22".to_string()));

        // With null terminators
        let result = parse_timestamp_to_iso("20240115T143022\0\0\0");
        assert_eq!(result, Some("2024-01-15T14:30:22".to_string()));

        // Too short
        let result = parse_timestamp_to_iso("20240115");
        assert_eq!(result, None);

        // Empty
        let result = parse_timestamp_to_iso("");
        assert_eq!(result, None);
    }
}
