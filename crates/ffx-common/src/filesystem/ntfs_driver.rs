// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! # NTFS Filesystem Driver
//!
//! Implements NTFS filesystem access using the ntfs crate.

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::sync::Arc;

use super::traits::{FilesystemDriver, FilesystemInfo, FilesystemType, SeekableBlockDevice};
use crate::vfs::{normalize_path, DirEntry, FileAttr, VfsError};
use ntfs::NtfsReadSeek;

mod compressed;
mod metadata;
mod record;
pub use metadata::{NtfsMetadata, NtfsStream, NtfsTimes};

/// Minimum number of boot-sector bytes needed for the NTFS signature and BPB fields we read.
const NTFS_BOOT_SECTOR_MIN_LEN: usize = 48;

// =============================================================================
// NTFS Driver
// =============================================================================

// Store each directory prefix once, including on disks with deep paths.
// Keep active ancestors available as a depth-first traversal enters new folders.
#[derive(Default)]
struct DirectoryRecords {
    children: HashMap<String, HashMap<String, (u64, u16)>>,
    count: usize,
}

impl DirectoryRecords {
    fn get(&self, path: &str) -> Option<u64> {
        self.reference(path).map(|v| v.0)
    }

    fn reference(&self, path: &str) -> Option<(u64, u16)> {
        let (parent, name) = path.rsplit_once('/')?;
        self.children.get(parent)?.get(name).copied()
    }

    #[cfg(test)]
    fn insert(&mut self, parent: &str, entries: &[DirEntry]) {
        self.insert_bounded(parent, entries, 262_144);
    }

    #[cfg(test)]
    fn insert_bounded(&mut self, parent: &str, entries: &[DirEntry], limit: usize) {
        self.insert_index(parent, entries, &vec![1; entries.len()], limit);
    }

    fn insert_index(
        &mut self,
        parent: &str,
        entries: &[DirEntry],
        sequences: &[u16],
        limit: usize,
    ) {
        if entries.is_empty()
            || entries.len() > limit
            || parent.len() > 1024
            || self.children.contains_key(parent)
        {
            return;
        }
        if self.count + entries.len() > limit {
            // Keep the current branch. Dropping a large parent during traversal
            // forces a linear directory scan for every remaining sibling.
            self.children.retain(|dir, files| {
                let ancestor = parent
                    .strip_prefix(dir.as_str())
                    .is_some_and(|suffix| suffix.starts_with('/'));
                if !ancestor {
                    self.count -= files.len();
                }
                ancestor
            });
            // Unusually wide nested folders may not fit together. Evict
            // the most distant ancestor first and keep the hard bound.
            while self.count + entries.len() > limit {
                let Some(dir) = self.children.keys().min_by_key(|dir| dir.len()).cloned() else {
                    break;
                };
                if let Some(files) = self.children.remove(&dir) {
                    self.count -= files.len();
                }
            }
        }
        let mut files = HashMap::with_capacity(entries.len());
        for (entry, &sequence) in entries.iter().zip(sequences) {
            if entry.name.contains('/') || entry.name.len() > 1024 {
                continue;
            }
            files
                .entry(entry.name.clone())
                .or_insert((entry.inode, sequence));
        }
        if !files.is_empty() {
            self.count += files.len();
            self.children.insert(parent.to_owned(), files);
        }
    }
}

/// NTFS filesystem driver
pub struct NtfsDriver {
    // Scoped to this read-only mount. The index already contains the exact MFT
    // reference needed by getattr/read, even for very large directories.
    records: parking_lot::RwLock<DirectoryRecords>,
    /// Filesystem info
    info: FilesystemInfo,
    /// Block device
    device: Arc<dyn SeekableBlockDevice>,
    /// Partition offset
    offset: u64,
    /// Partition size
    #[allow(dead_code)]
    size: u64,
}

impl NtfsDriver {
    /// Create a new NTFS driver
    pub fn new(
        device: Box<dyn SeekableBlockDevice>,
        offset: u64,
        size: u64,
    ) -> Result<Self, VfsError> {
        let device: Arc<dyn SeekableBlockDevice> = Arc::from(device);

        // Read boot sector to get volume info
        let mut boot_sector = vec![0u8; 512];
        let bytes_read = device
            .read_at(offset, &mut boot_sector)
            .map_err(|e| VfsError::IoError(e.to_string()))?;
        if bytes_read < NTFS_BOOT_SECTOR_MIN_LEN {
            return Err(VfsError::IoError(
                "NTFS boot sector is truncated".to_string(),
            ));
        }

        // Verify NTFS signature
        if &boot_sector[3..11] != b"NTFS    " {
            return Err(VfsError::Internal("Invalid NTFS signature".to_string()));
        }

        // Parse BPB
        let bytes_per_sector = u16::from_le_bytes([boot_sector[11], boot_sector[12]]) as u32;
        let sectors_per_cluster = boot_sector[13] as u32;
        let cluster_size = bytes_per_sector * sectors_per_cluster;

        // Get total sectors
        let total_sectors = u64::from_le_bytes([
            boot_sector[40],
            boot_sector[41],
            boot_sector[42],
            boot_sector[43],
            boot_sector[44],
            boot_sector[45],
            boot_sector[46],
            boot_sector[47],
        ]);
        let total_size = checked_ntfs_total_size(total_sectors, bytes_per_sector)?;

        let info = FilesystemInfo {
            fs_type: FilesystemType::Ntfs,
            label: None, // Will be read from $Volume later
            total_size,
            free_space: None, // Would need to scan $Bitmap
            cluster_size,
        };

        Ok(Self {
            records: Default::default(),
            info,
            device,
            offset,
            size,
        })
    }

    fn lookup<'n>(
        &self,
        fs: &'n ntfs::Ntfs,
        io: &mut NtfsIoWrapper,
        path: &str,
    ) -> Result<ntfs::NtfsFile<'n>, VfsError> {
        let record = self.records.read().reference(path);
        if let Some((record, sequence)) = record {
            let file = record::open(fs, io, record)?;
            if file.sequence_number() != sequence {
                return Err(VfsError::IoError("Stale cached NTFS reference".into()));
            }
            return Ok(file);
        }
        let root = record::open(fs, io, 5)?;
        if path == "/" {
            return Ok(root);
        }
        find_entry(fs, io, &root, path)
    }

    /// Create I/O wrapper for ntfs crate
    fn create_io_wrapper(&self) -> NtfsIoWrapper {
        NtfsIoWrapper {
            device: Arc::clone(&self.device),
            offset: self.offset,
            position: 0,
            size: self.size,
        }
    }
}

// NTFS reserves the first 16 MFT records. Ordinary dollar-prefixed
// files, including the recycle bin and its $I and $R entries, are evidence.
fn visible_ntfs_entry(name: &str, record: u64) -> bool {
    !(matches!(name, "." | "..") || (record < 16 && name.starts_with('$')))
}

fn checked_ntfs_total_size(total_sectors: u64, bytes_per_sector: u32) -> Result<u64, VfsError> {
    total_sectors
        .checked_mul(bytes_per_sector as u64)
        .ok_or_else(|| VfsError::IoError("NTFS total size overflowed u64".to_string()))
}

impl FilesystemDriver for NtfsDriver {
    fn info(&self) -> &FilesystemInfo {
        &self.info
    }

    fn getattr(&self, path: &str) -> Result<FileAttr, VfsError> {
        let normalized = normalize_path(path);
        let mut io = self.create_io_wrapper();

        let fs = ntfs::Ntfs::new(&mut io)
            .map_err(|e| VfsError::IoError(format!("Failed to open NTFS: {:?}", e)))?;

        let entry = self.lookup(&fs, &mut io, &normalized)?;
        let is_dir = entry.is_directory();
        let (parent_path, name) = normalized.rsplit_once('/').unwrap_or(("", ""));
        let parent = if parent_path.is_empty() {
            Some(5)
        } else {
            let cached = self.records.read().get(parent_path);
            cached.or_else(|| {
                self.lookup(&fs, &mut io, parent_path)
                    .ok()
                    .map(|f| f.file_record_number())
            })
        };
        // Match the exact link. An MFT record can have different $FILE_NAME
        // attributes for its DOS alias and for links in other directories.
        let meta = metadata::read_metadata(&entry, &mut io, parent, name)?;
        let size = if is_dir {
            0
        } else {
            meta.streams
                .iter()
                .find(|s| s.name.is_empty())
                .map_or(0, |s| s.size)
        };
        let times = meta.standard_information.as_ref();
        Ok(FileAttr {
            size,
            is_directory: is_dir,
            permissions: if is_dir { 0o555 } else { 0o444 },
            nlink: u32::from(meta.reference_count),
            inode: meta.record,
            created: times.and_then(|t| metadata::unix_ns(t.created)),
            modified: times.and_then(|t| metadata::unix_ns(t.modified)),
            accessed: times.and_then(|t| metadata::unix_ns(t.accessed)),
            ntfs: Some(Box::new(meta)),
            ..Default::default()
        })
    }

    fn readdir(&self, path: &str) -> Result<Vec<DirEntry>, VfsError> {
        let normalized = normalize_path(path);
        let mut io = self.create_io_wrapper();

        let fs = ntfs::Ntfs::new(&mut io)
            .map_err(|e| VfsError::IoError(format!("Failed to open NTFS: {:?}", e)))?;

        let dir = self.lookup(&fs, &mut io, &normalized)?;
        if !dir.is_directory() {
            return Err(VfsError::NotADirectory(normalized));
        }

        let index = dir
            .directory_index(&mut io)
            .map_err(|e| VfsError::IoError(format!("Failed to get directory index: {:?}", e)))?;

        let mut entries = Vec::new();
        let mut sequences = Vec::new();
        let mut iter = index.entries();

        while let Some(result) = iter.next(&mut io) {
            let entry =
                result.map_err(|e| VfsError::IoError(format!("Failed to read entry: {:?}", e)))?;

            let key = match entry.key() {
                Some(Ok(k)) => k,
                None => continue,
                Some(Err(e)) => return Err(VfsError::IoError(e.to_string())),
            };

            let name = key.name();
            let name_str = name.to_string_lossy();

            // Filter by reserved MFT record, never by the filename alone.
            let record = entry.file_reference().file_record_number();
            if !visible_ntfs_entry(&name_str, record) {
                continue;
            }

            let is_dir = key.is_directory();

            sequences.push(entry.file_reference().sequence_number());
            entries.push(DirEntry {
                name: name_str.to_string(),
                is_directory: is_dir,
                inode: record,
                file_type: if is_dir { 4 } else { 8 },
            });
        }

        // Publish only fully read directories. Bound the cache and fall back to
        // normal path resolution after eviction. Preserve exact case on disk.
        let prefix = normalized.trim_end_matches('/');
        self.records
            .write()
            .insert_index(prefix, &entries, &sequences, 262_144);
        Ok(entries)
    }

    fn read(&self, path: &str, offset: u64, size: usize) -> Result<Vec<u8>, VfsError> {
        self.read_stream(path, "", offset, size)
    }

    fn read_stream(
        &self,
        path: &str,
        stream: &str,
        offset: u64,
        size: usize,
    ) -> Result<Vec<u8>, VfsError> {
        let normalized = normalize_path(path);
        let mut io = self.create_io_wrapper();

        let fs = ntfs::Ntfs::new(&mut io)
            .map_err(|e| VfsError::IoError(format!("Failed to open NTFS: {:?}", e)))?;

        let entry = self.lookup(&fs, &mut io, &normalized)?;

        if entry.is_directory() && stream.is_empty() {
            return Err(VfsError::NotAFile(normalized));
        }
        // Exact selection avoids case folding and requires no $UpCase fallback.
        let invalid = |e: ntfs::NtfsError| VfsError::IoError(e.to_string());
        let mut attributes = entry.attributes();
        let item = loop {
            let item = attributes
                .next(&mut io)
                .ok_or_else(|| VfsError::IoError("Missing NTFS data stream".into()))?
                .map_err(invalid)?;
            let attr = item.to_attribute().map_err(invalid)?;
            if attr.ty().map_err(invalid)? == ntfs::NtfsAttributeType::Data
                && attr.name().map_err(invalid)?.to_string_lossy() == stream
            {
                break item;
            }
        };
        let data_attr = item.to_attribute().map_err(invalid)?;
        if data_attr
            .flags()
            .contains(ntfs::NtfsAttributeFlags::ENCRYPTED)
        {
            return Err(VfsError::IoError(
                "Cannot read encrypted NTFS stream".into(),
            ));
        }

        let file_size = data_attr.value_length();
        let actual_size = bounded_ntfs_read_len(file_size, offset, size)?;
        if data_attr
            .flags()
            .contains(ntfs::NtfsAttributeFlags::COMPRESSED)
        {
            return compressed::read(&mut io, &fs, &data_attr, offset, actual_size)
                .map_err(|e| VfsError::IoError(e.to_string()));
        }
        if actual_size == 0 {
            return Ok(Vec::new());
        }

        let mut buf = vec![0u8; actual_size];

        // Create a reader and read the data
        let mut reader = data_attr
            .value(&mut io)
            .map_err(|e| VfsError::IoError(format!("Failed to create reader: {:?}", e)))?;

        // Seek to offset
        reader
            .seek(&mut io, SeekFrom::Start(offset))
            .map_err(|e| VfsError::IoError(format!("Failed to seek: {:?}", e)))?;

        let mut bytes_read = 0usize;
        while bytes_read < actual_size {
            let chunk_read = reader
                .read(&mut io, &mut buf[bytes_read..])
                .map_err(|e| VfsError::IoError(format!("Failed to read: {:?}", e)))?;

            ensure_ntfs_read_progress(&normalized, offset, actual_size, bytes_read, chunk_read)?;
            bytes_read += chunk_read;
        }

        Ok(buf)
    }
}

// =============================================================================
// I/O Wrapper for NTFS
// =============================================================================

/// I/O wrapper that implements Read + Seek for ntfs crate
pub struct NtfsIoWrapper {
    device: Arc<dyn SeekableBlockDevice>,
    offset: u64,
    position: u64,
    size: u64,
}

impl Read for NtfsIoWrapper {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.position >= self.size {
            return Ok(0);
        }

        let absolute_offset = self.offset.checked_add(self.position).ok_or_else(|| {
            std::io::Error::new(ErrorKind::InvalidInput, "NTFS read offset overflow")
        })?;
        let available = checked_available_bytes(self.size, self.position).ok_or_else(|| {
            std::io::Error::new(ErrorKind::InvalidInput, "NTFS read position exceeded size")
        })?;
        let max_read = clamp_ntfs_read_size(available, buf.len());
        let bytes_read = self
            .device
            .read_at(absolute_offset, &mut buf[..max_read])
            .map_err(std::io::Error::other)?;
        self.position = self
            .position
            .checked_add(bytes_read as u64)
            .ok_or_else(|| {
                std::io::Error::new(ErrorKind::InvalidInput, "NTFS read position overflow")
            })?;
        Ok(bytes_read)
    }
}

impl Seek for NtfsIoWrapper {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let new_pos = match pos {
            SeekFrom::Start(p) => p,
            SeekFrom::Current(p) => checked_seek_position(self.position, p)?,
            SeekFrom::End(p) => checked_seek_position(self.size, p)?,
        };
        self.position = new_pos;
        Ok(new_pos)
    }
}

// =============================================================================
// Helper Functions
// =============================================================================

/// Find an entry by path
fn find_entry<'n, T: Read + Seek>(
    fs: &'n ntfs::Ntfs,
    io: &mut T,
    root: &ntfs::NtfsFile<'n>,
    path: &str,
) -> Result<ntfs::NtfsFile<'n>, VfsError> {
    let path = path.trim_start_matches('/');
    if path.is_empty() {
        return Err(VfsError::Internal("Cannot get entry for root".to_string()));
    }

    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut current = root.clone();

    for part in parts.iter() {
        if !current.is_directory() {
            return Err(VfsError::NotADirectory(path.to_string()));
        }

        let index = current
            .directory_index(io)
            .map_err(|e| VfsError::IoError(format!("Failed to get directory index: {:?}", e)))?;

        let mut found = None;
        let mut folded = None;
        let mut ambiguous = false;
        let mut iter = index.entries();

        while let Some(result) = iter.next(io) {
            let entry =
                result.map_err(|e| VfsError::IoError(format!("Failed to read entry: {:?}", e)))?;

            if let Some(Ok(key)) = entry.key() {
                let name = key.name().to_string_lossy();
                if name == *part {
                    found = Some(entry.file_reference());
                    break;
                }
                if name.eq_ignore_ascii_case(part)
                    && folded.replace(entry.file_reference()).is_some()
                {
                    ambiguous = true;
                }
            }
        }
        let reference = found
            .or(if ambiguous { None } else { folded })
            .ok_or_else(|| VfsError::NotFound(path.to_string()))?;
        current = record::open(fs, io, reference.file_record_number())?;
        if current.sequence_number() != reference.sequence_number() {
            return Err(VfsError::IoError("Stale NTFS file reference".into()));
        }
    }

    Ok(current)
}

fn clamp_ntfs_read_size(available: u64, requested: usize) -> usize {
    requested.min(usize::try_from(available).unwrap_or(usize::MAX))
}

fn checked_available_bytes(total_size: u64, offset: u64) -> Option<u64> {
    total_size.checked_sub(offset)
}

fn bounded_ntfs_read_len(
    file_size: u64,
    offset: u64,
    requested_size: usize,
) -> Result<usize, VfsError> {
    if offset > file_size {
        return Err(VfsError::OutOfBounds {
            offset,
            size: requested_size,
        });
    }

    let available = file_size - offset;
    Ok(clamp_ntfs_read_size(available, requested_size))
}

fn checked_seek_position(base: u64, delta: i64) -> std::io::Result<u64> {
    if delta >= 0 {
        base.checked_add(delta as u64)
            .ok_or_else(|| std::io::Error::new(ErrorKind::InvalidInput, "NTFS seek overflow"))
    } else {
        base.checked_sub(delta.unsigned_abs())
            .ok_or_else(|| std::io::Error::new(ErrorKind::InvalidInput, "NTFS seek before start"))
    }
}

fn ensure_ntfs_read_progress(
    path: &str,
    offset: u64,
    expected_size: usize,
    bytes_read: usize,
    chunk_read: usize,
) -> Result<(), VfsError> {
    if chunk_read == 0 {
        return Err(VfsError::IoError(format!(
            "NTFS file range read ended early for {path} at offset {offset}: read {bytes_read} of {expected_size} bytes"
        )));
    }

    Ok(())
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::super::traits::{BlockDevice, BlockReader, SeekableBlockDevice};
    use super::*;
    use ffx_errors::ContainerError;
    use std::io::Cursor;

    #[test]
    fn dollar_prefixed_evidence_is_distinct_from_reserved_mft_records() {
        for name in ["$Recycle.Bin", "$I123", "$R123", "$WINDOWS.~BT", "$MFT"] {
            assert!(visible_ntfs_entry(name, 42));
        }
        assert!(!visible_ntfs_entry("$MFT", 0));
        assert!(!visible_ntfs_entry("$Extend", 11));
        assert!(!visible_ntfs_entry(".", 50));
        assert!(!visible_ntfs_entry("..", 50));
    }

    #[test]
    fn directory_records_isolate_parents_and_exact_case() {
        let mut records = DirectoryRecords::default();
        let file = |name: &str, inode| DirEntry {
            name: name.to_string(),
            inode,
            is_directory: false,
            file_type: 8,
        };
        records.insert("", &[file("a", 1), file("A", 2), file("a/x", 3)]);
        records.insert("/a", &[file("a", 4)]);
        records.insert("/a", &[file("a", 4)]);
        assert_eq!(records.count, 3);
        assert_eq!(records.get("/a"), Some(1));
        assert_eq!(records.get("/A"), Some(2));
        assert_eq!(records.get("/a/a"), Some(4));
        assert_eq!(records.get("/a/x"), None);
    }

    #[test]
    fn eviction_keeps_active_ancestors_and_respects_the_record_budget() {
        let mut records = DirectoryRecords::default();
        let files = [
            DirEntry {
                name: "first".into(),
                inode: 11,
                is_directory: true,
                file_type: 4,
            },
            DirEntry {
                name: "second".into(),
                inode: 12,
                is_directory: true,
                file_type: 4,
            },
        ];
        for dir in [
            "/folder",
            "/folder/first",
            "/folder/first-extra",
            "/folder/first/first",
        ] {
            records.insert_bounded(dir, &files, 6);
        }
        assert_eq!(records.get("/folder/second"), Some(12));
        assert_eq!(records.get("/folder/first/second"), Some(12));
        assert_eq!(records.get("/folder/first-extra/first"), None);
        assert_eq!(records.count, 6);
        records.insert_bounded("/folder/first/first/first", &files, 6);
        assert_eq!(records.count, 6);
        assert_eq!(records.get("/folder/second"), None);
        assert_eq!(records.get("/folder/first/first/first/first"), Some(11));
    }

    #[test]
    fn test_ntfs_filesystem_type() {
        assert_eq!(FilesystemType::Ntfs.to_string(), "NTFS");
    }

    struct MockBlockDevice {
        data: Vec<u8>,
    }

    impl BlockDevice for MockBlockDevice {
        fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, ContainerError> {
            let start = usize::try_from(offset).unwrap_or(usize::MAX);
            if start >= self.data.len() {
                return Ok(0);
            }

            let to_read = buf.len().min(self.data.len() - start);
            buf[..to_read].copy_from_slice(&self.data[start..start + to_read]);
            Ok(to_read)
        }

        fn size(&self) -> u64 {
            self.data.len() as u64
        }
    }

    impl SeekableBlockDevice for MockBlockDevice {
        fn reader_at(&self, offset: u64) -> Box<dyn BlockReader> {
            let start = usize::try_from(offset).unwrap_or(self.data.len());
            Box::new(Cursor::new(
                self.data[start.min(self.data.len())..].to_vec(),
            ))
        }
    }

    #[test]
    fn test_clamp_ntfs_read_size_caps_large_available_length() {
        assert_eq!(clamp_ntfs_read_size(u64::MAX, 64), 64);
    }

    #[test]
    fn test_checked_available_bytes_rejects_underflow() {
        assert_eq!(checked_available_bytes(8, 4), Some(4));
        assert_eq!(checked_available_bytes(8, 8), Some(0));
        assert_eq!(checked_available_bytes(8, 9), None);
    }

    #[test]
    fn test_bounded_ntfs_read_len_allows_exact_eof() {
        assert_eq!(bounded_ntfs_read_len(8, 8, 16).unwrap(), 0);
    }

    #[test]
    fn test_bounded_ntfs_read_len_rejects_offset_past_eof() {
        let err = bounded_ntfs_read_len(8, 9, 16).unwrap_err();
        assert!(matches!(
            err,
            VfsError::OutOfBounds {
                offset: 9,
                size: 16
            }
        ));
    }

    #[test]
    fn test_bounded_ntfs_read_len_clamps_to_remaining() {
        assert_eq!(bounded_ntfs_read_len(8, 4, 16).unwrap(), 4);
    }

    #[test]
    fn test_checked_seek_position_rejects_underflow() {
        let err = checked_seek_position(4, -8).expect_err("seek before start should fail");
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
    }

    #[test]
    fn test_ensure_ntfs_read_progress_rejects_zero_chunk() {
        let err = ensure_ntfs_read_progress("/short.bin", 4, 16, 8, 0)
            .expect_err("zero-progress NTFS read should fail");

        assert!(matches!(err, VfsError::IoError(_)));
        assert!(err.to_string().contains("read 8 of 16 bytes"));
    }

    #[test]
    fn test_ntfs_io_wrapper_read_rejects_offset_overflow() {
        let device: Arc<dyn SeekableBlockDevice> = Arc::new(MockBlockDevice {
            data: vec![0u8; 16],
        });
        let mut io = NtfsIoWrapper {
            device,
            offset: u64::MAX,
            position: 1,
            size: 16,
        };
        let mut buf = [0u8; 4];

        let err = io.read(&mut buf).expect_err("offset overflow should fail");
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
    }

    #[test]
    fn test_ntfs_driver_new_rejects_short_boot_sector() {
        let device = Box::new(MockBlockDevice {
            data: vec![0u8; 16],
        });

        let err = match NtfsDriver::new(device, 0, 16) {
            Ok(_) => panic!("short boot sector should fail"),
            Err(err) => err,
        };
        assert!(matches!(err, VfsError::IoError(_)));
    }

    #[test]
    fn test_checked_ntfs_total_size_valid() {
        assert_eq!(checked_ntfs_total_size(8, 512).unwrap(), 4096);
    }

    #[test]
    fn test_checked_ntfs_total_size_rejects_overflow() {
        let err = checked_ntfs_total_size(u64::MAX, 2).expect_err("overflow should fail");
        assert!(matches!(err, VfsError::IoError(message) if message.contains("overflow")));
    }
}
