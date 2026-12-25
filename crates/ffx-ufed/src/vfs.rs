// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! # UFED Virtual Filesystem Implementation
//!
//! ## Section Brief
//! Read-only virtual filesystem implementation for UFED mobile extractions.
//! Provides safe, corruption-proof access to extraction contents.
//!
//! ### Key Types
//! - `UfedVfs` - Virtual filesystem for UFED extractions
//!
//! ### Features
//! - Read-only access prevents extraction corruption
//! - Access extracted file system contents
//! - Navigate UFED folder structure
//! - Support for UFD, UFDR, and UFED ZIP formats
//!
//! ### Usage
//! ```rust
//! use ffx_ufed::vfs::UfedVfs;
//! use ffx_common::vfs::VirtualFileSystem;
//! # let dir = tempfile::tempdir().unwrap();
//! # let folder = dir.path().join("sample.ufdr");
//! # std::fs::create_dir(&folder).unwrap();
//! # std::fs::write(folder.join("sample.log"), b"hello").unwrap();
//! # let path = folder.to_str().unwrap();
//! // Open an extracted UFDR folder.
//! let vfs = UfedVfs::open(path).unwrap();
//! let files = vfs.readdir("/").unwrap();
//! assert!(files.iter().any(|entry| entry.name == "sample.log"));
//! assert_eq!(vfs.read("/sample.log", 0, 5).unwrap(), b"hello");
//! ```

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use dashmap::DashMap;

use super::detection::detect_format;
use super::types::UfedFormat;
use ffx_common::vfs::{join_path, normalize_path, DirEntry, FileAttr, VfsError, VirtualFileSystem};

const MAX_UFED_VFS_SCAN_DEPTH: usize = 128;
const MAX_UFED_VFS_ENTRIES: usize = 250_000;

// =============================================================================
// UFED Virtual Filesystem
// =============================================================================

/// Virtual filesystem implementation for UFED extractions
///
/// Provides read-only access to UFED mobile extraction contents.
/// Supports both extracted folders and ZIP archives.
///
/// Uses `DashMap` for lock-free concurrent access to cached entries.
pub struct UfedVfs {
    /// Base path (extraction folder or ZIP file)
    #[allow(dead_code)]
    path: String,
    /// UFED format type
    #[allow(dead_code)]
    format: UfedFormat,
    /// Entry cache (path -> attributes) - lock-free concurrent map
    entries: DashMap<String, UfedEntry>,
    /// Directory children cache - lock-free concurrent map
    dir_children: DashMap<String, Vec<String>>,
    /// Next inode number - atomic for lock-free increment
    next_inode: AtomicU64,
    /// Whether this is a folder-based extraction
    is_folder: bool,
    /// Root folder path for folder-based extractions
    root_folder: Option<PathBuf>,
}

/// Cached UFED entry information
#[derive(Clone)]
struct UfedEntry {
    /// File attributes
    attr: FileAttr,
    /// Real path on disk (for folder mode)
    real_path: Option<PathBuf>,
}

impl UfedVfs {
    /// Open a UFED extraction for virtual filesystem access
    pub fn open(path: &str) -> Result<Self, VfsError> {
        let path_obj = std::path::Path::new(path);

        if !path_obj.exists() {
            return Err(VfsError::NotFound(path.to_string()));
        }

        let format = detect_format(path).ok_or_else(|| {
            VfsError::InvalidPath(format!("Not a recognized UFED format: {}", path))
        })?;

        let is_folder = path_obj.is_dir();
        let root_folder = if is_folder {
            Some(path_obj.to_path_buf())
        } else {
            // For ZIP files, check if there's an extracted folder
            path_obj.parent().map(|p| p.to_path_buf())
        };

        let vfs = Self {
            path: path.to_string(),
            format,
            entries: DashMap::new(),
            dir_children: DashMap::new(),
            next_inode: AtomicU64::new(2),
            is_folder,
            root_folder,
        };

        vfs.init_root()?;

        // If it's a folder, scan the contents
        if is_folder {
            vfs.scan_folder()?;
        }

        Ok(vfs)
    }

    /// Initialize the root directory entry
    fn init_root(&self) -> Result<(), VfsError> {
        let root_attr = FileAttr {
            size: 0,
            is_directory: true,
            permissions: 0o555,
            nlink: 2,
            inode: 1,
            ..Default::default()
        };

        let root_entry = UfedEntry {
            attr: root_attr,
            real_path: self.root_folder.clone(),
        };

        self.entries.insert("/".to_string(), root_entry);
        self.dir_children.insert("/".to_string(), Vec::new());

        Ok(())
    }

    /// Allocate a new inode number
    fn alloc_inode(&self) -> u64 {
        self.next_inode.fetch_add(1, Ordering::Relaxed)
    }

    /// Scan a folder-based extraction
    fn scan_folder(&self) -> Result<(), VfsError> {
        let root = self
            .root_folder
            .as_ref()
            .ok_or_else(|| VfsError::Internal("No root folder".to_string()))?;

        self.scan_dir_recursive(root, "/", 0)?;

        Ok(())
    }

    /// Recursively scan a directory
    fn scan_dir_recursive(
        &self,
        dir: &std::path::Path,
        vfs_path: &str,
        depth: usize,
    ) -> Result<(), VfsError> {
        if depth > MAX_UFED_VFS_SCAN_DEPTH || self.entries.len() >= MAX_UFED_VFS_ENTRIES {
            return Ok(());
        }

        let read_dir = fs::read_dir(dir).map_err(|e| VfsError::IoError(e.to_string()))?;

        let mut children = Vec::new();

        for entry in read_dir {
            if self.entries.len() >= MAX_UFED_VFS_ENTRIES {
                break;
            }

            let entry = entry.map_err(|e| VfsError::IoError(e.to_string()))?;
            let file_type = entry
                .file_type()
                .map_err(|e| VfsError::IoError(e.to_string()))?;
            if file_type.is_symlink() {
                continue;
            }

            let name = entry.file_name().to_string_lossy().to_string();
            let child_path = join_path(vfs_path, &name);
            let real_path = entry.path();

            let metadata = entry
                .metadata()
                .map_err(|e| VfsError::IoError(e.to_string()))?;

            let is_dir = metadata.is_dir();
            let inode = self.alloc_inode();

            let attr = FileAttr {
                size: if is_dir { 0 } else { metadata.len() },
                is_directory: is_dir,
                permissions: if is_dir { 0o555 } else { 0o444 },
                nlink: if is_dir { 2 } else { 1 },
                inode,
                modified: metadata
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos() as i64),
                ..Default::default()
            };

            self.entries.insert(
                child_path.clone(),
                UfedEntry {
                    attr,
                    real_path: Some(real_path.clone()),
                },
            );

            children.push(name);

            if is_dir {
                self.dir_children.insert(child_path.clone(), Vec::new());
            }
        }

        self.dir_children
            .insert(vfs_path.to_string(), children.clone());

        // Recurse into subdirectories
        for child_name in &children {
            let child_path = join_path(vfs_path, child_name);
            let real_path = dir.join(child_name);
            if real_path.is_dir() {
                self.scan_dir_recursive(&real_path, &child_path, depth + 1)?;
            }
        }

        Ok(())
    }

    /// Read file from folder-based extraction
    fn read_from_folder(&self, path: &str, offset: u64, size: usize) -> Result<Vec<u8>, VfsError> {
        let entry = self
            .entries
            .get(path)
            .ok_or_else(|| VfsError::NotFound(path.to_string()))?;

        if entry.attr.is_directory {
            return Err(VfsError::NotAFile(path.to_string()));
        }

        let real_path = entry
            .real_path
            .as_ref()
            .ok_or_else(|| VfsError::Internal("No real path for entry".to_string()))?;

        if offset > entry.attr.size {
            return Err(VfsError::OutOfBounds { offset, size });
        }

        if offset == entry.attr.size || size == 0 {
            return Ok(Vec::new());
        }

        let read_len = bounded_range_len(entry.attr.size, offset, size)?;
        let mut file = File::open(real_path).map_err(|e| VfsError::IoError(e.to_string()))?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| VfsError::IoError(e.to_string()))?;

        let mut data = Vec::with_capacity(read_len);
        file.take(read_len as u64)
            .read_to_end(&mut data)
            .map_err(|e| VfsError::IoError(e.to_string()))?;
        Ok(data)
    }
}

fn bounded_range_len(
    total_size: u64,
    offset: u64,
    requested_size: usize,
) -> Result<usize, VfsError> {
    if offset > total_size {
        return Err(VfsError::OutOfBounds {
            offset,
            size: requested_size,
        });
    }

    let remaining = total_size - offset;
    let remaining = usize::try_from(remaining).unwrap_or(usize::MAX);
    Ok(requested_size.min(remaining))
}

impl VirtualFileSystem for UfedVfs {
    fn getattr(&self, path: &str) -> Result<FileAttr, VfsError> {
        let normalized = normalize_path(path);

        self.entries
            .get(&normalized)
            .map(|e| e.attr.clone())
            .ok_or(VfsError::NotFound(normalized))
    }

    fn readdir(&self, path: &str) -> Result<Vec<DirEntry>, VfsError> {
        let normalized = normalize_path(path);

        // Verify it's a directory
        let entry = self
            .entries
            .get(&normalized)
            .ok_or_else(|| VfsError::NotFound(normalized.clone()))?;

        if !entry.attr.is_directory {
            return Err(VfsError::NotADirectory(normalized));
        }

        // Get children
        let children = self
            .dir_children
            .get(&normalized)
            .ok_or_else(|| VfsError::NotFound(normalized.clone()))?;

        let mut result = Vec::new();
        for child_name in children.iter() {
            let child_path = join_path(&normalized, child_name);
            if let Some(child_entry) = self.entries.get(&child_path) {
                result.push(DirEntry {
                    name: child_name.to_string(),
                    is_directory: child_entry.attr.is_directory,
                    inode: child_entry.attr.inode,
                    file_type: if child_entry.attr.is_directory { 4 } else { 8 },
                });
            }
        }

        Ok(result)
    }

    fn read(&self, path: &str, offset: u64, size: usize) -> Result<Vec<u8>, VfsError> {
        let normalized = normalize_path(path);

        if self.is_folder {
            self.read_from_folder(&normalized, offset, size)
        } else {
            // For ZIP-based UFED, extract file data from the ZIP archive
            let entry_path = normalized.trim_start_matches('/');
            crate::archive_ops::read_archive_file_range(&self.path, entry_path, offset, size)
                .map_err(|e| VfsError::IoError(format!("Failed to read from UFED ZIP: {}", e)))
        }
    }
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use ffx_common::vfs::VirtualFileSystem;

    #[test]
    fn test_ufed_vfs_format() {
        // Test that format enum works
        assert_eq!(UfedFormat::Ufd.to_string(), "UFD");
    }

    #[test]
    fn bounded_range_len_clamps_to_available_bytes() {
        assert_eq!(bounded_range_len(10, 4, 8).unwrap(), 6);
        assert_eq!(bounded_range_len(10, 4, 2).unwrap(), 2);
        assert_eq!(
            bounded_range_len(u64::MAX, u64::MAX - 3, usize::MAX).unwrap(),
            3
        );
    }

    #[test]
    fn bounded_range_len_allows_exact_eof() {
        assert_eq!(bounded_range_len(10, 10, 8).unwrap(), 0);
    }

    #[test]
    fn bounded_range_len_rejects_offset_past_eof() {
        let err = bounded_range_len(10, 11, 8).unwrap_err();
        assert!(matches!(
            err,
            VfsError::OutOfBounds {
                offset: 11,
                size: 8
            }
        ));
    }

    #[test]
    fn folder_vfs_read_returns_requested_range() {
        let temp = tempfile::TempDir::new().unwrap();
        let root = temp.path().join("case.ufd");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("evidence.bin"), b"abcdef").unwrap();

        let vfs = UfedVfs::open(root.to_str().unwrap()).unwrap();

        assert_eq!(vfs.read("/evidence.bin", 2, 3).unwrap(), b"cde");
        assert_eq!(vfs.read("/evidence.bin", 6, 3).unwrap(), b"");
        let err = vfs.read("/evidence.bin", u64::MAX, 3).unwrap_err();
        assert!(matches!(
            err,
            VfsError::OutOfBounds {
                offset: u64::MAX,
                size: 3
            }
        ));
    }

    #[cfg(unix)]
    #[test]
    fn folder_vfs_scan_skips_symlinked_directories() {
        let temp = tempfile::TempDir::new().unwrap();
        let root = temp.path().join("case.ufd");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("evidence.bin"), b"abcdef").unwrap();
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();

        let vfs = UfedVfs::open(root.to_str().unwrap()).unwrap();
        let root_entries = vfs.readdir("/").unwrap();

        assert!(root_entries
            .iter()
            .any(|entry| entry.name == "evidence.bin"));
        assert!(!root_entries.iter().any(|entry| entry.name == "loop"));
    }

    #[test]
    fn folder_vfs_scan_stops_beyond_depth_limit() {
        let temp = tempfile::TempDir::new().unwrap();
        let root = temp.path().join("case.ufd");
        std::fs::create_dir(&root).unwrap();
        let mut current = root.clone();
        let mut vfs_path = String::new();

        for depth in 0..=MAX_UFED_VFS_SCAN_DEPTH + 1 {
            let name = format!("d{depth}");
            current = current.join(&name);
            std::fs::create_dir(&current).unwrap();
            vfs_path.push('/');
            vfs_path.push_str(&name);
        }
        std::fs::write(current.join("too-deep.txt"), b"hidden").unwrap();

        let vfs = UfedVfs::open(root.to_str().unwrap()).unwrap();

        assert!(vfs.getattr(&format!("{vfs_path}/too-deep.txt")).is_err());
    }
}
