// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Nested container support - inline expansion of containers within containers.
//!
//! Provides extraction, caching, and browsing of nested containers (archives within
//! archives, forensic images within archives, etc.). Uses temp directory caching
//! to avoid repeated extraction of the same nested container.

use crate::archive;
use crate::archive::nested::{
    clear_cache, detect_nested_container_type, get_or_create_nested_temp,
    read_nested_container_entry_range,
};
use tracing::debug;

/// Nested container entry information
/// Unified type that works for any nested container type (archive, AD1, forensic image)
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NestedContainerEntry {
    /// Path within the nested container
    pub path: String,
    /// Filename only
    pub name: String,
    /// Whether this is a directory
    pub is_dir: bool,
    /// Uncompressed size
    pub size: u64,
    /// Hash/checksum if available (CRC32 for archives, MD5/SHA for AD1)
    pub hash: Option<String>,
    /// Last modified timestamp
    pub modified: Option<String>,
    /// Type of nested container this entry is from
    pub source_type: String,
    /// Whether this entry is itself a nested container
    pub is_nested_container: bool,
    /// Container type if this is a nested container
    pub nested_type: Option<String>,
}

/// Nested container info returned when first accessed
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NestedContainerInfo {
    /// Type of container (zip, ad1, e01, etc.)
    pub container_type: String,
    /// Total entry count
    pub entry_count: usize,
    /// Total size (uncompressed)
    pub total_size: u64,
    /// Whether container is encrypted
    pub encrypted: bool,
    /// Path where container was extracted (for forensic logging)
    pub temp_path: String,
    /// Original path within parent container
    pub original_path: String,
}

/// Check if a filename is a recognized container type
fn is_container_filename(filename: &str) -> bool {
    detect_nested_container_type(filename).is_some()
}

/// Read a chunk of bytes from an entry within a nested archive
///
/// Used for HexViewer to show nested archive file contents.
/// The entry path format is "nestedArchivePath::entryPath"
///
/// For example: "inner.zip::readme.txt" reads readme.txt from inner.zip
/// which is itself inside the parent container.
#[tauri::command]
pub async fn nested_archive_read_entry_chunk(
    #[allow(non_snake_case)] containerPath: String,
    #[allow(non_snake_case)] nestedArchivePath: String,
    #[allow(non_snake_case)] entryPath: String,
    offset: u64,
    size: u64,
) -> Result<Vec<u8>, String> {
    debug!("nested_archive_read_entry_chunk: container={}, nestedArchive='{}', entry='{}', offset={}, size={}", 
           containerPath, nestedArchivePath, entryPath, offset, size);

    tauri::async_runtime::spawn_blocking(move || {
        let size = usize::try_from(size)
            .map_err(|_| "Nested archive chunk size is too large to read".to_string())?;
        let data = read_nested_container_entry_range(
            &containerPath,
            &nestedArchivePath,
            &entryPath,
            offset,
            size,
        )?;
        debug!(
            "nested_archive_read_entry_chunk: Read {} bytes from nested entry",
            data.len()
        );

        Ok(data)
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

/// Get the tree of entries for a nested container
///
/// This extracts the nested container from its parent (caching the extraction)
/// and then lists its entries. Used for inline expansion in the evidence tree.
///
/// # Arguments
/// * `parentContainerPath` - Path to the outer container (e.g., "/path/to/outer.zip")
/// * `nestedEntryPath` - Path within the outer container (e.g., "folder/inner.ad1")
///
/// # Returns
/// Vector of entries from the nested container, with nested container detection
#[tauri::command]
pub async fn nested_container_get_tree(
    #[allow(non_snake_case)] parentContainerPath: String,
    #[allow(non_snake_case)] nestedEntryPath: String,
) -> Result<Vec<NestedContainerEntry>, String> {
    debug!(
        "nested_container_get_tree: parent={}, nested={}",
        parentContainerPath, nestedEntryPath
    );

    tauri::async_runtime::spawn_blocking(move || {
        // Extract nested container to temp (or get from cache)
        let temp_path = get_or_create_nested_temp(&parentContainerPath, &nestedEntryPath)?;

        // Detect the nested container type
        let nested_type =
            detect_nested_container_type(&nestedEntryPath).unwrap_or_else(|| "unknown".to_string());

        // List entries based on container type
        let entries: Vec<NestedContainerEntry> = match nested_type.as_str() {
            "ad1" => {
                // Use AD1 module
                match crate::ad1::get_tree(&temp_path) {
                    Ok(tree) => tree
                        .into_iter()
                        .map(|e| NestedContainerEntry {
                            path: e.path.clone(),
                            name: e.name.clone(),
                            is_dir: e.is_dir,
                            size: e.size,
                            // AD1 has md5_hash/sha1_hash, use md5 preferentially
                            hash: e.md5_hash.clone().or(e.sha1_hash.clone()),
                            modified: e.modified.clone(),
                            source_type: "ad1".to_string(),
                            is_nested_container: is_container_filename(&e.name),
                            nested_type: detect_nested_container_type(&e.name),
                        })
                        .collect(),
                    Err(e) => return Err(format!("Failed to read AD1 container: {}", e)),
                }
            }
            "zip" => match archive::list_zip_entries(&temp_path) {
                Ok(entries) => entries
                    .into_iter()
                    .map(|e| {
                        let name = std::path::Path::new(&e.path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&e.path)
                            .to_string();
                        NestedContainerEntry {
                            path: e.path.clone(),
                            name: name.clone(),
                            is_dir: e.is_directory,
                            size: e.size,
                            hash: Some(format!("{:08X}", e.crc32)),
                            modified: Some(e.last_modified),
                            source_type: "zip".to_string(),
                            is_nested_container: is_container_filename(&name),
                            nested_type: detect_nested_container_type(&name),
                        }
                    })
                    .collect(),
                Err(e) => return Err(format!("Failed to read ZIP container: {}", e)),
            },
            "7z" => match archive::sevenz::list_entries(&temp_path) {
                Ok(entries) => entries
                    .into_iter()
                    .map(|e| {
                        let name = std::path::Path::new(&e.path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&e.path)
                            .to_string();
                        NestedContainerEntry {
                            path: e.path.clone(),
                            name: name.clone(),
                            is_dir: e.is_directory,
                            size: e.size,
                            hash: Some(format!("{:08X}", e.crc32)),
                            modified: Some(e.last_modified),
                            source_type: "7z".to_string(),
                            is_nested_container: is_container_filename(&name),
                            nested_type: detect_nested_container_type(&name),
                        }
                    })
                    .collect(),
                Err(e) => return Err(format!("Failed to read 7z container: {}", e)),
            },
            "rar" => match archive::rar::list_entries(&temp_path) {
                Ok(entries) => entries
                    .into_iter()
                    .map(|e| {
                        let name = std::path::Path::new(&e.path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&e.path)
                            .to_string();
                        NestedContainerEntry {
                            path: e.path.clone(),
                            name: name.clone(),
                            is_dir: e.is_directory,
                            size: e.size,
                            hash: Some(format!("{:08X}", e.crc32)),
                            modified: Some(e.last_modified),
                            source_type: "rar".to_string(),
                            is_nested_container: is_container_filename(&name),
                            nested_type: detect_nested_container_type(&name),
                        }
                    })
                    .collect(),
                Err(e) => return Err(format!("Failed to read RAR container: {}", e)),
            },
            "tar" => {
                match archive::tar::list_entries(&temp_path) {
                    Ok(entries) => entries
                        .into_iter()
                        .map(|e| {
                            let name = std::path::Path::new(&e.path)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(&e.path)
                                .to_string();
                            NestedContainerEntry {
                                path: e.path.clone(),
                                name: name.clone(),
                                is_dir: e.is_directory,
                                size: e.size,
                                hash: None, // TAR doesn't have checksums
                                modified: Some(e.last_modified),
                                source_type: "tar".to_string(),
                                is_nested_container: is_container_filename(&name),
                                nested_type: detect_nested_container_type(&name),
                            }
                        })
                        .collect(),
                    Err(e) => return Err(format!("Failed to read TAR container: {}", e)),
                }
            }
            "ufed" | "ufd" | "ufdr" | "ufdx" => match crate::ufed::get_tree(&temp_path) {
                Ok(entries) => entries
                    .into_iter()
                    .map(|e| NestedContainerEntry {
                        path: e.path.clone(),
                        name: e.name.clone(),
                        is_dir: e.is_dir,
                        size: e.size,
                        hash: e.hash.clone(),
                        modified: e.modified.clone(),
                        source_type: "ufed".to_string(),
                        is_nested_container: is_container_filename(&e.name),
                        nested_type: detect_nested_container_type(&e.name),
                    })
                    .collect(),
                Err(e) => return Err(format!("Failed to read UFED container: {}", e)),
            },
            "l01" => match crate::ewf::parse_l01_file_tree(&temp_path) {
                Ok(tree) => tree
                    .entries
                    .into_iter()
                    .map(|entry| NestedContainerEntry {
                        path: entry.path.clone(),
                        name: entry.name.clone(),
                        is_dir: entry.is_directory,
                        size: entry.size,
                        hash: entry.md5_hash.clone().or(entry.sha1_hash.clone()),
                        modified: if entry.modification_time != 0 {
                            Some(
                                chrono::DateTime::from_timestamp(entry.modification_time, 0)
                                    .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
                                    .unwrap_or_default(),
                            )
                        } else {
                            None
                        },
                        source_type: "l01".to_string(),
                        is_nested_container: is_container_filename(&entry.name),
                        nested_type: detect_nested_container_type(&entry.name),
                    })
                    .collect(),
                Err(e) => return Err(format!("Failed to read L01 container: {}", e)),
            },
            _ => {
                // Try libarchive as universal fallback
                match archive::libarchive_list_all(&temp_path) {
                    Ok(entries) => entries
                        .into_iter()
                        .map(|e| NestedContainerEntry {
                            path: e.path.clone(),
                            name: e.name.clone(),
                            is_dir: e.is_dir,
                            size: e.size,
                            hash: None,
                            modified: e.mtime.map(|t| {
                                chrono::DateTime::from_timestamp(t, 0)
                                    .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
                                    .unwrap_or_default()
                            }),
                            source_type: nested_type.clone(),
                            is_nested_container: is_container_filename(&e.name),
                            nested_type: detect_nested_container_type(&e.name),
                        })
                        .collect(),
                    Err(e) => {
                        return Err(format!(
                            "Unsupported nested container type '{}': {}",
                            nested_type, e
                        ))
                    }
                }
            }
        };

        debug!("nested_container_get_tree: found {} entries", entries.len());
        Ok(entries)
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

/// Get info about a nested container without listing all entries
#[tauri::command]
pub async fn nested_container_get_info(
    #[allow(non_snake_case)] parentContainerPath: String,
    #[allow(non_snake_case)] nestedEntryPath: String,
) -> Result<NestedContainerInfo, String> {
    debug!(
        "nested_container_get_info: parent={}, nested={}",
        parentContainerPath, nestedEntryPath
    );

    tauri::async_runtime::spawn_blocking(move || {
        // Extract nested container to temp (or get from cache)
        let temp_path = get_or_create_nested_temp(&parentContainerPath, &nestedEntryPath)?;

        // Detect the nested container type
        let container_type =
            detect_nested_container_type(&nestedEntryPath).unwrap_or_else(|| "unknown".to_string());

        // Get quick info based on type
        let (entry_count, total_size, encrypted) = match container_type.as_str() {
            "zip" => {
                let meta = archive::extraction::get_zip_entry_count(&temp_path)
                    .map_err(|e| e.to_string())?;
                (meta, 0u64, false)
            }
            "7z" => match archive::sevenz::list_entries(&temp_path) {
                Ok(entries) => {
                    let total: u64 = entries.iter().map(|e| e.size).sum();
                    (entries.len(), total, false)
                }
                Err(_) => (0, 0, false),
            },
            "ad1" => {
                // Use get_stats which gathers container statistics
                match crate::ad1::get_stats(&temp_path) {
                    Ok(stats) => (stats.total_items as usize, stats.total_size, false),
                    Err(_) => (0, 0, false),
                }
            }
            "ufed" | "ufd" | "ufdr" | "ufdx" => match crate::ufed::get_tree(&temp_path) {
                Ok(entries) => {
                    let total: u64 = entries.iter().map(|entry| entry.size).sum();
                    (entries.len(), total, false)
                }
                Err(_) => (0, 0, false),
            },
            "l01" => match crate::ewf::parse_l01_file_tree(&temp_path) {
                Ok(tree) => {
                    let total: u64 = tree.entries.iter().map(|entry| entry.size).sum();
                    (tree.entries.len(), total, false)
                }
                Err(_) => (0, 0, false),
            },
            _ => (0, 0, false),
        };

        Ok(NestedContainerInfo {
            container_type,
            entry_count,
            total_size,
            encrypted,
            temp_path,
            original_path: nestedEntryPath,
        })
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

/// Clear the nested container cache (called on app exit or manually)
#[tauri::command]
pub async fn nested_container_clear_cache() -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(clear_cache()))
        .await
        .map_err(|e| format!("Task failed: {}", e))?
}
