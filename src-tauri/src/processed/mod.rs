// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Processed Database Support
//!
//! This module handles detection and parsing of processed forensic databases
//! from tools like Magnet AXIOM, Cellebrite Physical Analyzer, X-Ways, etc.
//!
//! These are DISTINCT from raw evidence containers (E01, AD1, L01) - they contain
//! parsed/processed results from forensic examinations.

pub mod autopsy;
pub mod axiom;
pub mod cellebrite;
pub mod commands;
pub mod detection;
pub mod types;

pub use commands::*;
pub use detection::*;
pub use types::*;

use crate::containers::ContainerError;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Resolve the actual spelling on disk, including cases copied from Windows.
/// Prefer the canonical name, then a case-insensitive match, then (when
/// requested) another file with the same extension in stable filename order.
fn case_file(dir: &Path, name: &str, fallback_extension: Option<&str>) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let file_name = entry.file_name();
            let priority = if file_name == name {
                0
            } else if file_name.eq_ignore_ascii_case(name) {
                1
            } else if fallback_extension.is_some_and(|ext| {
                Path::new(&file_name)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(ext))
            }) {
                2
            } else {
                return None;
            };
            entry
                .file_type()
                .ok()?
                .is_file()
                .then(|| (priority, entry.path()))
        })
        .min()
        .map(|(_, path)| path)
}

pub(crate) fn read_utf8_file_with_limit(
    path: &Path,
    max_bytes: u64,
    label: &str,
) -> Result<String, ContainerError> {
    let metadata = fs::metadata(path)?;
    if metadata.len() > max_bytes {
        return Err(ContainerError::InvalidFormat(format!(
            "{} exceeds {} byte limit: {}",
            label,
            max_bytes,
            path.display()
        )));
    }

    let file = fs::File::open(path)?;
    let mut bytes = Vec::with_capacity(metadata.len().min(max_bytes) as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)?;

    if bytes.len() as u64 > max_bytes {
        return Err(ContainerError::InvalidFormat(format!(
            "{} exceeds {} byte limit while reading: {}",
            label,
            max_bytes,
            path.display()
        )));
    }

    String::from_utf8(bytes).map_err(ContainerError::from)
}
