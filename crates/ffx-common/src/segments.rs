// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

// Shared segment discovery utilities for forensic container parsers
//
// Handles multi-segment forensic images in various formats:
// - Numbered segments: .001, .002, .003, etc.
// - E01 segments: .E01, .E02, ..., .E99, then .Ex00, .Ex01, etc.
// - AD1 segments: .ad1, .ad2, .ad3, etc.

use std::fs;
use std::path::{Path, PathBuf};
use tracing::{debug, trace};

use ffx_errors::ContainerError;

// =============================================================================
// Numbered Segment Discovery (.001, .002, etc.)
// =============================================================================

fn numbered_segment_parts(filename: &str) -> Option<(&str, usize)> {
    let (base, ext) = filename.rsplit_once('.')?;
    // The width is a minimum: after .999 the next volume is .1000.
    if ext.len() < 3
        || (ext.len() > 3 && ext.starts_with('0'))
        || !ext.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((base, ext.parse().ok()?))
}

/// Discover a contiguous set of numbered segments starting from any member.
/// Non-numbered files are read individually without enumerating the directory.
pub fn discover_numbered_segments(path: &str) -> Result<(Vec<PathBuf>, Vec<u64>), String> {
    let path = Path::new(path);
    let filename = path
        .file_name()
        .ok_or("Invalid filename")?
        .to_string_lossy();
    let single_file = || {
        let size = fs::metadata(path)
            .map_err(|e| format!("Failed to get file size: {e}"))?
            .len();
        Ok((vec![path.to_path_buf()], vec![size]))
    };
    let Some((base, requested)) = numbered_segment_parts(&filename) else {
        return single_file();
    };

    // An absent number may be a gap rather than the end of the image. Examine
    // the whole directory once, including parts whose basename differs in case.
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let base_lower = base.to_lowercase();
    let mut parts = std::collections::BTreeMap::new();
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Failed to list segments in {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Failed to read segment directory: {e}"))?;
        let filename = entry.file_name();
        let Some((stem, number)) = filename.to_str().and_then(numbered_segment_parts) else {
            continue;
        };
        if stem.to_lowercase() == base_lower && parts.insert(number, entry.path()).is_some() {
            return Err(format!("Ambiguous segment: {base}.{number:03}"));
        }
    }

    // Only gaps inside a known range can be inferred. Some images start at
    // .000, others at .001, and a standalone file can have any numeric suffix.
    if !parts.contains_key(&requested) {
        return Err(format!("Missing segment: {base}.{requested:03}"));
    }
    let first = parts.keys().next().copied().unwrap_or(requested);
    if first > 999 {
        // Without a three-digit set, keep ordinary names like report.2024 separate.
        return single_file();
    }
    let mut paths = Vec::with_capacity(parts.len());
    let mut sizes = Vec::with_capacity(parts.len());
    for (expected, (number, part)) in (first..).zip(parts) {
        if number != expected {
            return Err(format!("Missing segment: {base}.{expected:03}"));
        }
        let metadata = fs::metadata(&part)
            .map_err(|e| format!("Failed to read segment {}: {e}", part.display()))?;
        paths.push(part);
        sizes.push(metadata.len());
    }
    Ok((paths, sizes))
}

// =============================================================================
// AD1 Segment Discovery (.ad1, .ad2, .ad3, etc.)
// =============================================================================

/// Check if filename is an AD1 segment (.ad1, .ad2, etc.)
pub fn is_ad1_segment(filename: &str) -> bool {
    let lower = filename.to_lowercase();
    if let Some(ext_start) = lower.rfind('.') {
        let ext = &lower[ext_start + 1..];
        if ext.starts_with("ad") && ext.len() >= 3 {
            let num_part = &ext[2..];
            return !num_part.is_empty() && num_part.chars().all(|c| c.is_ascii_digit());
        }
    }
    false
}

/// Check if this is the first AD1 segment (.ad1)
pub fn is_first_ad1_segment(filename: &str) -> bool {
    filename.to_lowercase().ends_with(".ad1")
}

/// Extract segment number from AD1 filename (.ad1 -> 1, .ad2 -> 2, etc.)
pub fn extract_ad1_segment_number(filename: &str) -> Option<u32> {
    let lower = filename.to_lowercase();
    if let Some(ext_start) = lower.rfind('.') {
        let ext = &lower[ext_start + 1..];
        if ext.starts_with("ad") && ext.len() >= 3 {
            return ext[2..].parse::<u32>().ok();
        }
    }
    None
}

/// Build the path for an AD1 segment given base path and segment number
pub fn build_ad1_segment_path(base_path: &str, segment_num: u32) -> String {
    // Handle empty path case
    if base_path.is_empty() {
        return String::new();
    }

    let path = Path::new(base_path);
    let parent = path.parent().unwrap_or(Path::new("."));
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    parent
        .join(format!("{}.ad{}", stem, segment_num))
        .to_string_lossy()
        .to_string()
}

/// Discover AD1 segments starting from the first segment
/// Returns (paths, sizes, missing_segments)
pub fn discover_ad1_segments(
    base_path: &str,
    expected_count: u32,
) -> (Vec<PathBuf>, Vec<u64>, Vec<String>) {
    debug!(base_path, expected_count, "Discovering AD1 segments");
    let path = Path::new(base_path);
    let parent = path.parent().unwrap_or(Path::new("."));
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    let mut paths = Vec::with_capacity(expected_count as usize);
    let mut sizes = Vec::with_capacity(expected_count as usize);
    let mut missing = Vec::new();

    for i in 1..=expected_count {
        let segment_name = format!("{}.ad{}", stem, i);
        let segment_path = parent.join(&segment_name);

        if segment_path.exists() {
            let size = fs::metadata(&segment_path).map(|m| m.len()).unwrap_or(0);
            trace!(segment = i, size, "Found AD1 segment");
            paths.push(segment_path);
            sizes.push(size);
        } else {
            // Try lowercase
            let segment_name_lower = segment_name.to_lowercase();
            let segment_path_lower = parent.join(&segment_name_lower);
            if segment_path_lower.exists() {
                let size = fs::metadata(&segment_path_lower)
                    .map(|m| m.len())
                    .unwrap_or(0);
                trace!(segment = i, size, "Found AD1 segment (lowercase)");
                paths.push(segment_path_lower);
                sizes.push(size);
            } else {
                debug!(segment = i, segment_name, "Missing AD1 segment");
                missing.push(segment_name);
            }
        }
    }

    debug!(
        found = paths.len(),
        missing = missing.len(),
        "AD1 segment discovery complete"
    );
    (paths, sizes, missing)
}

// =============================================================================
// E01 Segment Discovery (.E01, .E02, ..., .Ex01, etc.)
// =============================================================================

/// Discover E01 segments (.E01, .E02, ..., .E99, .Ex00, .Ex01, etc.)
pub fn discover_e01_segments(base_path: &str) -> Result<Vec<PathBuf>, ContainerError> {
    debug!(base_path, "Discovering E01 segments");
    let path = Path::new(base_path);
    let parent = path.parent().ok_or("Invalid path")?;
    let stem = path.file_stem().ok_or("No filename")?.to_string_lossy();

    let mut paths = vec![path.to_path_buf()];

    for i in 2..=999 {
        let segment_name = if i <= 99 {
            format!("{}.E{:02}", stem, i)
        } else {
            // After E99 comes Ex00, Ex01, etc.
            format!("{}.Ex{:02}", stem, i - 99)
        };

        let segment_path = parent.join(&segment_name);
        if segment_path.exists() {
            trace!(segment = i, ?segment_path, "Found E01 segment");
            paths.push(segment_path);
        } else {
            // Also try lowercase
            let segment_name_lower = segment_name.to_lowercase();
            let segment_path_lower = parent.join(&segment_name_lower);
            if segment_path_lower.exists() {
                trace!(
                    segment = i,
                    ?segment_path_lower,
                    "Found E01 segment (lowercase)"
                );
                paths.push(segment_path_lower);
            } else {
                break;
            }
        }
    }

    debug!(segment_count = paths.len(), "E01 segments discovered");
    Ok(paths)
}

// =============================================================================
// L01 Segment Discovery (.L01, .L02, ..., .L99, .LAA, ..., .LZZ)
// =============================================================================

/// Generate the expected L01 segment extension for a given segment number.
///
/// Follows the same scheme as the L01 writer:
/// - Segments 1–99: `.L01` ... `.L99`
/// - Segments 100+: `.LAA`, `.LAB`, ... `.LZZ` (676 additional)
fn l01_segment_extension(segment_number: u16, v2_logical: bool) -> String {
    let prefix = if v2_logical { "Lx" } else { "L" };
    if segment_number <= 99 {
        format!("{prefix}{:02}", segment_number.max(1))
    } else {
        let idx = (segment_number - 100) as u32;
        let first = (b'A' + (idx / 26) as u8) as char;
        let second = (b'A' + (idx % 26) as u8) as char;
        format!("{prefix}{first}{second}")
    }
}

/// Discover L01 segments (.L01, .L02, ..., .L99, .LAA, ..., .LZZ)
///
/// Starting from the base `.L01` path, scans for consecutive segment files.
/// Maximum 775 segments (99 numeric + 676 letter pairs).
pub fn discover_l01_segments(base_path: &str) -> Result<Vec<PathBuf>, ContainerError> {
    debug!(base_path, "Discovering L01 segments");
    let path = Path::new(base_path);
    let parent = path.parent().ok_or("Invalid path")?;
    let stem = path.file_stem().ok_or("No filename")?.to_string_lossy();
    let v2_logical = path
        .extension()
        .map(|extension| extension.to_string_lossy().eq_ignore_ascii_case("lx01"))
        .unwrap_or(false);

    let mut paths = vec![path.to_path_buf()];

    // Max segments: 99 numeric + 676 letter pairs = 775
    for i in 2..=775u16 {
        let ext = l01_segment_extension(i, v2_logical);
        let segment_name = format!("{}.{}", stem, ext);

        let segment_path = parent.join(&segment_name);
        if segment_path.exists() {
            trace!(segment = i, ?segment_path, "Found L01 segment");
            paths.push(segment_path);
        } else {
            // Also try lowercase
            let segment_name_lower = format!("{}.{}", stem, ext.to_lowercase());
            let segment_path_lower = parent.join(&segment_name_lower);
            if segment_path_lower.exists() {
                trace!(
                    segment = i,
                    ?segment_path_lower,
                    "Found L01 segment (lowercase)"
                );
                paths.push(segment_path_lower);
            } else {
                break;
            }
        }
    }

    debug!(segment_count = paths.len(), "L01 segments discovered");
    Ok(paths)
}

/// Check if a filename is an L01 segment file (L01, L02, ..., L99, LAA, ..., LZZ)
pub fn is_l01_segment(filename: &str) -> bool {
    let lower = filename.to_lowercase();
    if let Some(dot_pos) = lower.rfind('.') {
        let ext = &lower[dot_pos + 1..];
        let rest = if ext.len() == 3 && ext.starts_with('l') {
            &ext[1..]
        } else if ext.len() == 4 && ext.starts_with("lx") {
            &ext[2..]
        } else {
            ""
        };
        if !rest.is_empty() {
            // L01–L99 (numeric)
            if rest.chars().all(|c| c.is_ascii_digit()) {
                return true;
            }
            // LAA–LZZ (letter pairs)
            if rest.len() == 2 && rest.chars().all(|c| c.is_ascii_lowercase()) {
                return true;
            }
        }
    }
    false
}

// =============================================================================
// Utility Functions
// =============================================================================

/// Check if filename is a numbered segment (.001, .002, etc.)
pub fn is_numbered_segment(filename: &str) -> bool {
    numbered_segment_parts(filename).is_some()
}

/// Check if file is part of a segmented series (E01, L01, AD1, or numbered)
pub fn is_segmented_file(filename: &str) -> bool {
    let lower = filename.to_lowercase();
    lower.ends_with(".e01")
        || lower.ends_with(".e02")
        || lower.ends_with(".ex01")
        || is_numbered_segment(filename)
        || is_ad1_segment(filename)
        || is_l01_segment(filename)
}

/// Get the base name without segment number for grouping
/// Example: "image.001" -> "image", "image.E01" -> "image"
pub fn get_segment_basename(filename: &str) -> String {
    let lower = filename.to_lowercase();

    // Handle .E01, .E02, etc.
    if lower.ends_with(".e01") {
        return filename[..filename.len() - 4].to_string();
    }

    // Handle .001, .002, etc.
    if let Some(dot_pos) = filename.rfind('.') {
        let ext = &filename[dot_pos + 1..];
        if ext.len() == 3 && ext.chars().all(|c| c.is_ascii_digit()) {
            return filename[..dot_pos].to_string();
        }
    }

    filename.to_string()
}

/// Get the path to the first available segment given any segment path
/// Tries .001 first, then scans for the lowest numbered segment
pub fn get_first_segment_path(path: &str) -> String {
    let path_obj = Path::new(path);
    if let Some(parent) = path_obj.parent() {
        if let Some(filename) = path_obj.file_name() {
            let filename_str = filename.to_string_lossy();
            if let Some(dot_pos) = filename_str.rfind('.') {
                let base = &filename_str[..dot_pos];

                // Try .001 first (most common)
                let first_seg = format!("{}.001", base);
                let first_path = parent.join(&first_seg);
                if first_path.exists() {
                    return first_path.to_string_lossy().to_string();
                }

                // If .001 doesn't exist, find the lowest numbered segment
                for num in 2..=999 {
                    let seg_name = format!("{}.{:03}", base, num);
                    let seg_path = parent.join(&seg_name);
                    if seg_path.exists() {
                        return seg_path.to_string_lossy().to_string();
                    }
                }
            }
        }
    }
    // Return original path if we can't find any lower segment
    path.to_string()
}

/// Calculate total size of all segments in a series
pub fn calculate_total_segment_size(dir: &Path, basename: &str) -> Option<(u64, Option<u32>)> {
    let mut total = 0u64;
    let mut count = 0u32;

    // Try common segment patterns
    let patterns = [format!("{}.E01", basename), format!("{}.001", basename)];

    for pattern in &patterns {
        let mut segment_num = 1;
        // Limit to 100 segments max to prevent infinite loops
        while segment_num <= 100 {
            let segment_name = if pattern.contains(".E01") {
                if segment_num == 1 {
                    format!("{}.E01", basename)
                } else {
                    format!("{}.E{:02}", basename, segment_num)
                }
            } else {
                format!("{}.{:03}", basename, segment_num)
            };

            let segment_path = dir.join(&segment_name);
            if let Ok(metadata) = segment_path.metadata() {
                total += metadata.len();
                count += 1;
                segment_num += 1;
            } else {
                // Stop at first missing segment
                break;
            }
        }

        if total > 0 {
            return Some((total, if count > 1 { Some(count) } else { None }));
        }
    }

    None
}

/// Extract segment number from segment name (e.g., "SCHARDT.001" -> 1)
pub fn extract_segment_number(name: &str) -> Option<u32> {
    // Try to find numeric extension
    if let Some(dot_pos) = name.rfind('.') {
        let ext = &name[dot_pos + 1..];
        if let Ok(num) = ext.parse::<u32>() {
            return Some(num);
        }
        // Also handle E01 format
        let ext_lower = ext.to_lowercase();
        if ext_lower.starts_with('e') && ext_lower.len() >= 2 {
            if let Ok(num) = ext_lower[1..].parse::<u32>() {
                return Some(num);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_segments_reject_gaps_even_when_later_parts_have_different_case() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("disk.001");
        let last = dir.path().join("DiSk.099");
        fs::write(&first, b"first").unwrap();
        fs::write(&last, b"later").unwrap();
        for path in [&first, &last] {
            let err = discover_numbered_segments(path.to_str().unwrap()).unwrap_err();
            assert!(err.contains(".002"), "{err}");
        }
    }

    #[test]
    fn numbered_segments_reject_missing_requested_part() {
        let dir = tempfile::tempdir().unwrap();
        let second = dir.path().join("disk.002");
        fs::write(&second, b"second").unwrap();
        let first = dir.path().join("disk.001");
        let err = discover_numbered_segments(first.to_str().unwrap()).unwrap_err();
        assert!(err.contains(".001"), "{err}");
    }

    #[test]
    fn numbered_segments_allow_standalone_and_contiguous_sets_across_numbering_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        for extensions in [
            &["042"][..],
            &["000", "001", "002"],
            &["998", "999", "1000"],
        ] {
            let paths: Vec<_> = extensions
                .iter()
                .map(|ext| {
                    let path = dir.path().join(format!("image-{}.{ext}", extensions[0]));
                    fs::write(&path, b"x").unwrap();
                    path
                })
                .collect();
            for path in &paths {
                let (found, sizes) = discover_numbered_segments(path.to_str().unwrap()).unwrap();
                assert_eq!(found, paths);
                assert_eq!(sizes, vec![1; paths.len()]);
            }
        }
    }

    #[test]
    fn standalone_year_extensions_do_not_create_a_numbered_image() {
        let dir = tempfile::tempdir().unwrap();
        let report = dir.path().join("report.2024");
        fs::write(&report, b"one").unwrap();
        fs::write(dir.path().join("report.2025"), b"two").unwrap();
        let (found, sizes) = discover_numbered_segments(report.to_str().unwrap()).unwrap();
        assert_eq!(found, vec![report]);
        assert_eq!(sizes, vec![3]);
    }

    #[test]
    fn numbered_segments_sort_mixed_case_parts_and_ignore_unrelated_files() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("my.disk.001");
        let second = dir.path().join("My.DiSk.002");
        fs::write(&second, b"bb").unwrap();
        fs::write(&first, b"a").unwrap();
        fs::write(dir.path().join("another.disk.005"), b"unrelated").unwrap();
        fs::write(dir.path().join("my.disk.003.txt"), b"notes").unwrap();
        let (paths, sizes) = discover_numbered_segments(second.to_str().unwrap()).unwrap();
        assert_eq!(paths, vec![first, second]);
        assert_eq!(sizes, vec![1, 2]);
    }

    #[test]
    fn test_is_numbered_segment() {
        assert!(is_numbered_segment("image.001"));
        assert!(is_numbered_segment("image.002"));
        assert!(is_numbered_segment("IMAGE.001"));
        assert!(!is_numbered_segment("image.dd"));
        assert!(!is_numbered_segment("image.e01"));
        assert!(!is_numbered_segment("image.01")); // Only 2 digits
    }

    #[test]
    fn test_is_ad1_segment() {
        assert!(is_ad1_segment("evidence.ad1"));
        assert!(is_ad1_segment("evidence.ad2"));
        assert!(is_ad1_segment("evidence.AD1"));
        assert!(is_ad1_segment("evidence.ad10"));
        assert!(!is_ad1_segment("evidence.add")); // Not numeric
        assert!(!is_ad1_segment("evidence.a1")); // Missing 'd'
        assert!(!is_ad1_segment("evidence.txt"));
    }

    #[test]
    fn test_extract_ad1_segment_number() {
        assert_eq!(extract_ad1_segment_number("evidence.ad1"), Some(1));
        assert_eq!(extract_ad1_segment_number("evidence.ad2"), Some(2));
        assert_eq!(extract_ad1_segment_number("evidence.ad10"), Some(10));
        assert_eq!(extract_ad1_segment_number("evidence.AD1"), Some(1));
        assert_eq!(extract_ad1_segment_number("evidence.txt"), None);
    }

    #[test]
    fn test_get_segment_basename() {
        assert_eq!(get_segment_basename("image.001"), "image");
        assert_eq!(get_segment_basename("image.E01"), "image");
        assert_eq!(get_segment_basename("image.dd"), "image.dd");
        assert_eq!(get_segment_basename("SCHARDT.001"), "SCHARDT");
    }

    #[test]
    fn test_is_segmented_file() {
        assert!(is_segmented_file("image.001"));
        assert!(is_segmented_file("image.E01"));
        assert!(is_segmented_file("image.e01"));
        assert!(is_segmented_file("evidence.ad1"));
        assert!(is_segmented_file("evidence.ad2"));
        assert!(is_segmented_file("evidence.L01"));
        assert!(is_segmented_file("evidence.l01"));
        assert!(is_segmented_file("evidence.L02"));
        assert!(is_segmented_file("evidence.LAA"));
        assert!(!is_segmented_file("image.dd"));
    }

    #[test]
    fn test_extract_segment_number() {
        assert_eq!(extract_segment_number("SCHARDT.001"), Some(1));
        assert_eq!(extract_segment_number("image.E01"), Some(1));
        assert_eq!(extract_segment_number("image.E99"), Some(99));
        assert_eq!(extract_segment_number("image.dd"), None);
    }

    #[test]
    fn test_is_l01_segment() {
        assert!(is_l01_segment("evidence.L01"));
        assert!(is_l01_segment("evidence.l01"));
        assert!(is_l01_segment("evidence.L99"));
        assert!(is_l01_segment("evidence.LAA"));
        assert!(is_l01_segment("evidence.laa"));
        assert!(is_l01_segment("evidence.LZZ"));
        assert!(is_l01_segment("evidence.Lx01"));
        assert!(is_l01_segment("evidence.lx02"));
        assert!(is_l01_segment("evidence.LxAA"));
        assert!(!is_l01_segment("evidence.E01"));
        assert!(!is_l01_segment("evidence.txt"));
        assert!(!is_l01_segment("evidence.L0")); // Only 2 chars after L
    }

    #[test]
    fn test_l01_segment_extension() {
        assert_eq!(l01_segment_extension(1, false), "L01");
        assert_eq!(l01_segment_extension(2, false), "L02");
        assert_eq!(l01_segment_extension(50, false), "L50");
        assert_eq!(l01_segment_extension(99, false), "L99");
        assert_eq!(l01_segment_extension(100, false), "LAA");
        assert_eq!(l01_segment_extension(101, false), "LAB");
        assert_eq!(l01_segment_extension(125, false), "LAZ");
        assert_eq!(l01_segment_extension(126, false), "LBA");
        assert_eq!(l01_segment_extension(1, true), "Lx01");
        assert_eq!(l01_segment_extension(2, true), "Lx02");
        assert_eq!(l01_segment_extension(100, true), "LxAA");
    }

    #[test]
    fn test_discover_l01_segments_single() {
        let tmp = tempfile::TempDir::new().unwrap();
        let l01_path = tmp.path().join("evidence.L01");
        std::fs::write(&l01_path, b"LVF\x09\x0a\x0d\xff\x00").unwrap();

        let result = discover_l01_segments(l01_path.to_str().unwrap()).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0], l01_path);
    }

    #[test]
    fn test_discover_l01_segments_multiple() {
        let tmp = tempfile::TempDir::new().unwrap();
        let l01_path = tmp.path().join("case.L01");
        let l02_path = tmp.path().join("case.L02");
        let l03_path = tmp.path().join("case.L03");
        std::fs::write(&l01_path, b"LVF\x09\x0a\x0d\xff\x00").unwrap();
        std::fs::write(&l02_path, b"LVF\x09\x0a\x0d\xff\x00").unwrap();
        std::fs::write(&l03_path, b"LVF\x09\x0a\x0d\xff\x00").unwrap();

        let result = discover_l01_segments(l01_path.to_str().unwrap()).unwrap();
        assert_eq!(result.len(), 3);
    }

    #[test]
    fn test_discover_lx01_segments_multiple() {
        let tmp = tempfile::TempDir::new().unwrap();
        let lx01_path = tmp.path().join("case.Lx01");
        let lx02_path = tmp.path().join("case.Lx02");
        let lx03_path = tmp.path().join("case.Lx03");
        std::fs::write(&lx01_path, b"LVF2\x0d\x0a\x81\x00").unwrap();
        std::fs::write(&lx02_path, b"LVF2\x0d\x0a\x81\x00").unwrap();
        std::fs::write(&lx03_path, b"LVF2\x0d\x0a\x81\x00").unwrap();

        let result = discover_l01_segments(lx01_path.to_str().unwrap()).unwrap();
        assert_eq!(result, vec![lx01_path, lx02_path, lx03_path]);
    }
}
