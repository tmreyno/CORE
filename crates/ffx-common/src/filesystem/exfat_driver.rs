// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! # exFAT Filesystem Driver
//!
//! Read-only exFAT filesystem driver for forensic disk images.
//! Implements the FilesystemDriver trait by manually parsing on-disk structures.
//!
//! ## exFAT On-Disk Layout
//! ```text
//! ┌──────────────────────────────────────────────────────┐
//! │  Boot Sector (sector 0)  — VBR with exFAT params     │
//! │  Backup Boot Sector (sector 12)                      │
//! ├──────────────────────────────────────────────────────┤
//! │  FAT Region  — Cluster allocation table              │
//! ├──────────────────────────────────────────────────────┤
//! │  Cluster Heap  — File/directory data starting at     │
//! │                  cluster 2                           │
//! └──────────────────────────────────────────────────────┘
//! ```
//!
//! ## Directory Entry Types
//! - 0x85: File Directory Entry (primary)
//! - 0xC0: Stream Extension Entry (file size, start cluster, flags)
//! - 0xC1: File Name Extension Entry (up to 15 UTF-16 chars per entry)
//! - 0x83: Volume Label Entry
//! - 0x81: Allocation Bitmap Entry
//! - 0x82: Up-Case Table Entry

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tracing::debug;

use super::traits::{FilesystemDriver, FilesystemInfo, FilesystemType, SeekableBlockDevice};
use crate::vfs::{DirEntry, FileAttr, VfsError};

// =============================================================================
// Constants
// =============================================================================

/// exFAT boot sector signature
const EXFAT_SIGNATURE: &[u8; 8] = b"EXFAT   ";
/// Boot signature at offset 510
const BOOT_SIGNATURE: u16 = 0xAA55;

// Directory entry type codes
const ENTRY_TYPE_END: u8 = 0x00;
const ENTRY_TYPE_FILE: u8 = 0x85;
const ENTRY_TYPE_STREAM: u8 = 0xC0;
const ENTRY_TYPE_FILENAME: u8 = 0xC1;
const ENTRY_TYPE_VOLUME_LABEL: u8 = 0x83;
#[allow(dead_code)] // Forensic format constant — retained for documentation
const ENTRY_TYPE_ALLOC_BITMAP: u8 = 0x81;
#[allow(dead_code)] // Forensic format constant — retained for documentation
const ENTRY_TYPE_UPCASE: u8 = 0x82;

// File attribute flags (in File Directory Entry)
const ATTR_READ_ONLY: u16 = 0x01;
#[allow(dead_code)] // Forensic format constant — retained for documentation
const ATTR_HIDDEN: u16 = 0x02;
#[allow(dead_code)] // Forensic format constant — retained for documentation
const ATTR_SYSTEM: u16 = 0x04;
const ATTR_DIRECTORY: u16 = 0x10;
#[allow(dead_code)] // Forensic format constant — retained for documentation
const ATTR_ARCHIVE: u16 = 0x20;

// Stream extension flags
const STREAM_FLAG_NO_FAT_CHAIN: u8 = 0x02;
/// exFAT directories may contain at most 256 MiB of 32-byte slots.
const MAX_DIRECTORY_BYTES: usize = 256 * 1024 * 1024;
const MAX_CACHED_ENTRIES: usize = 262_144;

fn exfat_entry(data: &[u8], offset: usize) -> Option<&[u8]> {
    let end = offset.checked_add(32)?;
    data.get(offset..end)
}

// =============================================================================
// Boot Sector
// =============================================================================

/// Parsed exFAT boot sector
///
/// All fields are retained for forensic completeness, even if not all are
/// actively used by the read-only driver. The full boot sector structure
/// is important for format documentation and potential future use.
#[derive(Debug, Clone)]
#[allow(dead_code)]
struct ExFatBootSector {
    /// Bytes per sector (power of 2, typically 512)
    bytes_per_sector_shift: u8,
    /// Sectors per cluster (power of 2)
    sectors_per_cluster_shift: u8,
    /// Number of FATs (1 or 2)
    number_of_fats: u8,
    /// Offset of first FAT in sectors
    fat_offset: u32,
    /// Length of FAT in sectors  
    fat_length: u32,
    /// Offset of cluster heap in sectors
    cluster_heap_offset: u32,
    /// Total clusters in cluster heap
    cluster_count: u32,
    /// First cluster of root directory
    root_directory_cluster: u32,
    /// Volume serial number
    volume_serial: u32,
    /// Volume label (from boot sector — may be overridden by dir entry)
    volume_label: Option<String>,
    /// Computed: bytes per sector
    bytes_per_sector: u32,
    /// Computed: bytes per cluster
    bytes_per_cluster: u32,
    /// Computed: total volume size
    volume_size: u64,
}

impl ExFatBootSector {
    /// Parse boot sector from raw bytes (must be at least 512 bytes)
    fn parse(data: &[u8]) -> Result<Self, VfsError> {
        if data.len() < 512 {
            return Err(VfsError::Internal("Boot sector too small".to_string()));
        }

        // Verify signature at offset 3
        if &data[3..11] != EXFAT_SIGNATURE {
            return Err(VfsError::Internal("Not an exFAT filesystem".to_string()));
        }

        // Verify boot signature at offset 510
        let sig = u16::from_le_bytes([data[510], data[511]]);
        if sig != BOOT_SIGNATURE {
            return Err(VfsError::Internal(format!(
                "Invalid boot signature: 0x{:04X} (expected 0xAA55)",
                sig
            )));
        }

        let bytes_per_sector_shift = data[108];
        let sectors_per_cluster_shift = data[109];
        let number_of_fats = data[110];
        let fat_offset = u32::from_le_bytes([data[80], data[81], data[82], data[83]]);
        let fat_length = u32::from_le_bytes([data[84], data[85], data[86], data[87]]);
        let cluster_heap_offset = u32::from_le_bytes([data[88], data[89], data[90], data[91]]);
        let cluster_count = u32::from_le_bytes([data[92], data[93], data[94], data[95]]);
        let root_directory_cluster = u32::from_le_bytes([data[96], data[97], data[98], data[99]]);
        let volume_serial = u32::from_le_bytes([data[100], data[101], data[102], data[103]]);

        // Validate ranges
        if !(9..=12).contains(&bytes_per_sector_shift) {
            return Err(VfsError::Internal(format!(
                "Invalid bytes_per_sector_shift: {} (must be 9-12)",
                bytes_per_sector_shift
            )));
        }
        if sectors_per_cluster_shift > 25u8.saturating_sub(bytes_per_sector_shift) {
            return Err(VfsError::Internal(format!(
                "Invalid sectors_per_cluster_shift: {}",
                sectors_per_cluster_shift
            )));
        }

        let bytes_per_sector = 1u32 << bytes_per_sector_shift;
        let bytes_per_cluster = bytes_per_sector << sectors_per_cluster_shift;
        let volume_size = (cluster_count as u64) * (bytes_per_cluster as u64);

        Ok(ExFatBootSector {
            bytes_per_sector_shift,
            sectors_per_cluster_shift,
            number_of_fats,
            fat_offset,
            fat_length,
            cluster_heap_offset,
            cluster_count,
            root_directory_cluster,
            volume_serial,
            volume_label: None,
            bytes_per_sector,
            bytes_per_cluster,
            volume_size,
        })
    }

    /// Calculate byte offset for a given cluster number
    fn cluster_offset(&self, cluster: u32) -> Result<u64, VfsError> {
        if cluster < 2 {
            return Err(VfsError::IoError(
                "exFAT cluster numbers below 2 are reserved".to_string(),
            ));
        }

        let heap_start = (self.cluster_heap_offset as u64)
            .checked_mul(self.bytes_per_sector as u64)
            .ok_or_else(|| VfsError::IoError("exFAT heap offset overflowed u64".to_string()))?;
        let cluster_span = (u64::from(cluster) - 2)
            .checked_mul(self.bytes_per_cluster as u64)
            .ok_or_else(|| VfsError::IoError("exFAT cluster span overflowed u64".to_string()))?;

        heap_start
            .checked_add(cluster_span)
            .ok_or_else(|| VfsError::IoError("exFAT cluster offset overflowed u64".to_string()))
    }
}

fn checked_exfat_absolute_offset(base: u64, relative: u64, context: &str) -> Result<u64, VfsError> {
    base.checked_add(relative)
        .ok_or_else(|| VfsError::IoError(format!("{} offset overflowed u64", context)))
}

fn checked_exfat_capacity(capacity: usize, context: &str) -> Result<Vec<u8>, VfsError> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(capacity)
        .map_err(|_| VfsError::IoError(format!("{} allocation too large", context)))?;
    Ok(buf)
}

fn checked_exfat_file_size(size: u64) -> Result<usize, VfsError> {
    usize::try_from(size)
        .map_err(|_| VfsError::IoError("exFAT file size does not fit in usize".to_string()))
}

fn checked_exfat_cluster_number(start_cluster: u32, index: usize) -> Result<u32, VfsError> {
    let index = u32::try_from(index)
        .map_err(|_| VfsError::IoError("exFAT cluster index does not fit in u32".to_string()))?;
    start_cluster
        .checked_add(index)
        .ok_or_else(|| VfsError::IoError("exFAT cluster number overflowed u32".to_string()))
}

fn checked_exfat_read_bounds(
    file_size: u64,
    offset: u64,
    requested_size: usize,
) -> Result<Option<std::ops::Range<usize>>, VfsError> {
    if offset > file_size {
        return Err(VfsError::OutOfBounds {
            offset,
            size: requested_size,
        });
    }

    if requested_size == 0 || offset == file_size {
        return Ok(None);
    }

    let remaining = file_size - offset;
    let actual_size = requested_size.min(usize::try_from(remaining).unwrap_or(usize::MAX));
    let start = usize::try_from(offset)
        .map_err(|_| VfsError::IoError("exFAT read offset does not fit in usize".to_string()))?;
    let end = start
        .checked_add(actual_size)
        .ok_or_else(|| VfsError::IoError("exFAT read range overflowed usize".to_string()))?;

    Ok(Some(start..end))
}

// =============================================================================
// Parsed Directory Entry
// =============================================================================

/// A fully parsed file/directory entry combining File + Stream + FileName entries
#[derive(Debug, Clone)]
struct ExFatFileEntry {
    /// File name (UTF-8)
    name: String,
    /// Whether this is a directory
    is_directory: bool,
    /// Stream length, including the allocated directory extent. The root
    /// directory has no stream extension and uses its FAT chain instead.
    size: u64,
    /// Initialized prefix of a stream. The remaining logical bytes read as zeros.
    valid_size: u64,
    /// First cluster of data
    start_cluster: u32,
    /// Whether the allocation is contiguous (no FAT chain needed)
    no_fat_chain: bool,
    /// File attributes
    attributes: u16,
    /// Unix timestamps in nanoseconds.
    created: Option<i64>,
    modified: Option<i64>,
    accessed: Option<i64>,
}

#[derive(Default)]
struct DirectoryListing {
    entries: Vec<ExFatFileEntry>,
    by_name: HashMap<String, usize>,
}

// The stream size and allocation mode matter if damaged entries share a cluster.
type DirectoryKey = (u32, u64, bool);

// =============================================================================
// exFAT Driver
// =============================================================================

/// Read-only exFAT filesystem driver
pub struct ExFatDriver {
    /// Underlying block device
    device: Arc<dyn SeekableBlockDevice>,
    /// Partition offset in bytes
    offset: u64,
    /// Absolute upper bound of this partition, excluding any following volume.
    partition_end: u64,
    /// Parsed boot sector
    boot: ExFatBootSector,
    /// Filesystem info
    info: FilesystemInfo,
    /// Avoid rescanning large directories for every stat and content read.
    directories: parking_lot::RwLock<HashMap<DirectoryKey, Arc<DirectoryListing>>>,
}

impl ExFatDriver {
    /// Create a new exFAT driver for the given block device and partition
    pub fn new(
        device: Box<dyn SeekableBlockDevice>,
        offset: u64,
        size: u64,
    ) -> Result<Self, VfsError> {
        let device: Arc<dyn SeekableBlockDevice> = Arc::from(device);

        let partition_end = if size == 0 {
            device.size()
        } else {
            checked_exfat_absolute_offset(offset, size, "exFAT partition")?
        };
        if partition_end.saturating_sub(offset) < 512 {
            return Err(VfsError::IoError("Short exFAT partition".into()));
        }

        // Read boot sector
        let mut buf = vec![0u8; 512];
        let read = device
            .read_at(offset, &mut buf)
            .map_err(|e| VfsError::IoError(format!("Failed to read exFAT boot sector: {}", e)))?;

        if read != buf.len() {
            return Err(VfsError::IoError("Short exFAT boot sector".into()));
        }
        let boot = ExFatBootSector::parse(&buf)?;

        debug!(
            "exFAT: bytes_per_sector={}, bytes_per_cluster={}, cluster_count={}, root_cluster={}, heap_offset={}",
            boot.bytes_per_sector, boot.bytes_per_cluster,
            boot.cluster_count, boot.root_directory_cluster, boot.cluster_heap_offset
        );

        let total_size = if size > 0 { size } else { boot.volume_size };

        let info = FilesystemInfo {
            fs_type: FilesystemType::ExFat,
            label: None,
            total_size,
            free_space: None, // Would require reading allocation bitmap
            cluster_size: boot.bytes_per_cluster,
        };

        let mut driver = ExFatDriver {
            device,
            offset,
            partition_end,
            boot,
            info,
            directories: Default::default(),
        };
        if let Ok(root_data) = driver.read_cluster(driver.boot.root_directory_cluster) {
            driver.info.label = Self::find_volume_label(&root_data);
        }
        Ok(driver)
    }

    fn check_partition_range(&self, offset: u64, size: usize) -> Result<(), VfsError> {
        if offset < self.offset || self.partition_end.saturating_sub(offset) < size as u64 {
            return Err(VfsError::OutOfBounds { offset, size });
        }
        Ok(())
    }

    /// Read a single cluster's data
    fn read_cluster(&self, cluster: u32) -> Result<Vec<u8>, VfsError> {
        let cluster_offset = checked_exfat_absolute_offset(
            self.offset,
            self.boot.cluster_offset(cluster)?,
            "exFAT cluster",
        )?;
        let cluster_len = checked_exfat_file_size(self.boot.bytes_per_cluster as u64)?;
        self.check_partition_range(cluster_offset, cluster_len)?;
        let mut buf = vec![0u8; cluster_len];
        let read = self
            .device
            .read_at(cluster_offset, &mut buf)
            .map_err(|e| VfsError::IoError(format!("Failed to read cluster {}: {}", cluster, e)))?;
        if read != cluster_len {
            return Err(VfsError::IoError(format!(
                "Short exFAT directory cluster {cluster}"
            )));
        }
        Ok(buf)
    }

    /// Read a FAT entry to find the next cluster in a chain
    fn read_fat_entry(&self, cluster: u32) -> Result<u32, VfsError> {
        let fat_offset = (self.boot.fat_offset as u64)
            .checked_mul(self.boot.bytes_per_sector as u64)
            .ok_or_else(|| VfsError::IoError("exFAT FAT offset overflowed u64".to_string()))?;
        let entry_offset = u64::from(cluster).checked_mul(4).ok_or_else(|| {
            VfsError::IoError("exFAT FAT entry offset overflowed u64".to_string())
        })?;
        if entry_offset + 4
            > u64::from(self.boot.fat_length) * u64::from(self.boot.bytes_per_sector)
        {
            return Err(VfsError::IoError("exFAT chain entry outside FAT".into()));
        }
        let fat_byte_offset = checked_exfat_absolute_offset(
            self.offset,
            fat_offset.checked_add(entry_offset).ok_or_else(|| {
                VfsError::IoError("exFAT FAT byte offset overflowed u64".to_string())
            })?,
            "exFAT FAT entry",
        )?;
        self.check_partition_range(fat_byte_offset, 4)?;
        let mut buf = [0u8; 4];
        let read = self
            .device
            .read_at(fat_byte_offset, &mut buf)
            .map_err(|e| VfsError::IoError(format!("Failed to read FAT entry: {}", e)))?;
        if read != buf.len() {
            return Err(VfsError::IoError("Short exFAT chain entry".into()));
        }
        Ok(u32::from_le_bytes(buf))
    }

    /// A search header or viewer page should only fetch the intersecting bytes.
    /// For fragmented files, traverse preceding FAT links without reading data.
    fn read_file_range(
        &self,
        entry: &ExFatFileEntry,
        range: std::ops::Range<usize>,
    ) -> Result<Vec<u8>, VfsError> {
        let cluster_len = self.boot.bytes_per_cluster as usize;
        let first = range.start / cluster_len;
        let valid_end = range.end.min(checked_exfat_file_size(entry.valid_size)?);
        let end = valid_end.div_ceil(cluster_len);
        if entry.start_cluster < 2
            || entry.start_cluster - 2 >= self.boot.cluster_count
            || range.end.div_ceil(cluster_len) > self.boot.cluster_count as usize
        {
            return Err(VfsError::IoError("Invalid exFAT file extent".into()));
        }
        let mut result = checked_exfat_capacity(range.len(), "exFAT file range")?;
        result.resize(range.len(), 0);
        // Do not expose uninitialized allocation bytes through the logical file.
        if range.start >= valid_end {
            return Ok(result);
        }
        let initialized = valid_end - range.start;
        let mut cluster = entry.start_cluster;
        let mut visited = HashSet::new();
        let start = if entry.no_fat_chain { first } else { 0 };
        for index in start..end {
            if entry.no_fat_chain {
                cluster = checked_exfat_cluster_number(entry.start_cluster, index)?;
            } else if index > 0 {
                cluster = self.read_fat_entry(cluster)?;
            }
            if !(2..0xFFFFFFF7).contains(&cluster)
                || cluster - 2 >= self.boot.cluster_count
                || (!entry.no_fat_chain && !visited.insert(cluster))
            {
                return Err(VfsError::IoError(format!(
                    "Invalid exFAT cluster chain for {}",
                    entry.name
                )));
            }
            if index < first {
                continue;
            }
            let skip = if index == first {
                range.start % cluster_len
            } else {
                0
            };
            let disk = checked_exfat_absolute_offset(
                self.offset,
                self.boot.cluster_offset(cluster)?,
                "exFAT file cluster",
            )?;
            let disk = checked_exfat_absolute_offset(disk, skip as u64, "exFAT file range")?;
            let dest = (index * cluster_len).saturating_sub(range.start);
            let count = (cluster_len - skip).min(initialized - dest);
            self.check_partition_range(disk, count)?;
            let read = self
                .device
                .read_at(disk, &mut result[dest..dest + count])
                .map_err(|e| VfsError::IoError(format!("exFAT file read failed: {e}")))?;
            if read != count {
                return Err(VfsError::IoError(format!(
                    "Short exFAT read for {}: expected {count}, read {read}",
                    entry.name
                )));
            }
        }
        Ok(result)
    }

    /// Follow the root FAT chain or a subdirectory's declared stream. Retain
    /// only the current cluster and one pending entry set across boundaries.
    fn read_directory(&self, entry: &ExFatFileEntry) -> Result<DirectoryListing, VfsError> {
        let cluster_len = self.boot.bytes_per_cluster as usize;
        let root = entry.name.is_empty();
        let limit = if root {
            MAX_DIRECTORY_BYTES
        } else {
            checked_exfat_file_size(entry.size)?
        };
        if limit == 0 || limit > MAX_DIRECTORY_BYTES || limit % cluster_len != 0 {
            return Err(VfsError::IoError("Invalid exFAT directory length".into()));
        }
        let mut listing = DirectoryListing::default();
        let mut cluster = entry.start_cluster;
        let mut visited = HashSet::new();
        let mut pending = Vec::new();
        let mut remaining = 0usize;
        'chain: for index in 0..limit / cluster_len {
            if !(2..0xFFFFFFF7).contains(&cluster)
                || cluster - 2 >= self.boot.cluster_count
                || (!entry.no_fat_chain && !visited.insert(cluster))
            {
                return Err(VfsError::IoError(format!(
                    "Invalid exFAT directory chain at cluster {cluster}"
                )));
            }
            let data = self.read_cluster(cluster)?;
            for slot in data.as_chunks::<32>().0 {
                if slot[0] == ENTRY_TYPE_END {
                    break 'chain;
                }
                if remaining == 0 {
                    if slot[0] != ENTRY_TYPE_FILE {
                        continue;
                    }
                    // The one-byte secondary count bounds this buffer to 8 KiB.
                    remaining = 1 + usize::from(slot[1]);
                }
                pending.extend_from_slice(slot);
                remaining -= 1;
                if remaining == 0 {
                    let child = self.parse_file_entry_set(&pending, 0).ok_or_else(|| {
                        VfsError::IoError("Malformed exFAT file entry set".into())
                    })?;
                    listing
                        .by_name
                        .entry(child.name.to_ascii_lowercase())
                        .or_insert(listing.entries.len());
                    listing.entries.push(child);
                    pending.clear();
                }
            }
            let at_limit = (index + 1) * cluster_len == limit;
            if !root && at_limit {
                break;
            }
            if entry.no_fat_chain {
                cluster = checked_exfat_cluster_number(entry.start_cluster, index + 1)?;
            } else {
                cluster = self.read_fat_entry(cluster)?;
                if root && cluster == u32::MAX {
                    break;
                }
            }
            if at_limit {
                return Err(VfsError::IoError(
                    "exFAT root directory exceeds size limit".into(),
                ));
            }
        }
        if remaining != 0 {
            return Err(VfsError::IoError("Truncated exFAT file entry set".into()));
        }
        Ok(listing)
    }

    /// Publish only complete directory listings. Do not hold the cache lock
    /// while accessing the image or retain unbounded metadata across folders.
    fn directory(&self, entry: &ExFatFileEntry) -> Result<Arc<DirectoryListing>, VfsError> {
        if !entry.is_directory {
            return Err(VfsError::NotADirectory(entry.name.clone()));
        }
        let key = (entry.start_cluster, entry.size, entry.no_fat_chain);
        if let Some(cached) = self.directories.read().get(&key) {
            return Ok(Arc::clone(cached));
        }
        let listing = Arc::new(self.read_directory(entry)?);
        if listing.entries.len() <= MAX_CACHED_ENTRIES {
            let mut cache = self.directories.write();
            let total: usize = cache.values().map(|dir| dir.entries.len()).sum();
            if cache.len() >= 128 || total + listing.entries.len() > MAX_CACHED_ENTRIES {
                cache.clear();
            }
            cache.insert(key, Arc::clone(&listing));
        }
        Ok(listing)
    }

    /// Find volume label from root directory entries
    fn find_volume_label(dir_data: &[u8]) -> Option<String> {
        let mut offset = 0;
        while let Some(entry) = exfat_entry(dir_data, offset) {
            let entry_type = entry[0];
            if entry_type == ENTRY_TYPE_END {
                break;
            }
            if entry_type == ENTRY_TYPE_VOLUME_LABEL {
                let char_count = entry[1] as usize;
                if char_count > 0 && char_count <= 11 {
                    let byte_len = char_count.checked_mul(2)?;
                    let label_bytes = entry.get(2..2usize.checked_add(byte_len)?)?;
                    let chars: Vec<u16> = label_bytes
                        .chunks(2)
                        .map(|c| u16::from_le_bytes([c[0], c.get(1).copied().unwrap_or(0)]))
                        .collect();
                    return Some(String::from_utf16_lossy(&chars).trim().to_string());
                }
            }
            offset += 32;
        }
        None
    }

    /// Parse a complete File entry set (File + Stream + FileName entries)
    fn parse_file_entry_set(&self, data: &[u8], file_offset: usize) -> Option<ExFatFileEntry> {
        let entry = exfat_entry(data, file_offset)?;
        if entry[0] != ENTRY_TYPE_FILE {
            return None;
        }

        let secondary_count = entry[1] as usize;
        let attributes = u16::from_le_bytes([entry[4], entry[5]]);
        let is_directory = (attributes & ATTR_DIRECTORY) != 0;

        // Parse timestamps (DOS format at offsets 8, 12, 16)
        let created = Self::timestamp(&entry[8..12], entry[20], entry[22]);
        let modified = Self::timestamp(&entry[12..16], entry[21], entry[23]);
        let accessed = Self::timestamp(&entry[16..20], 0, entry[24]);

        // Next entry should be Stream Extension (0xC0)
        let stream_offset = file_offset.checked_add(32)?;
        let stream = exfat_entry(data, stream_offset)?;
        if stream[0] != ENTRY_TYPE_STREAM {
            return None;
        }

        let general_flags = stream[1];
        let no_fat_chain = (general_flags & STREAM_FLAG_NO_FAT_CHAIN) != 0;
        let name_length = stream[3] as usize;
        let start_cluster = u32::from_le_bytes([stream[20], stream[21], stream[22], stream[23]]);
        let data_length = u64::from_le_bytes([
            stream[24], stream[25], stream[26], stream[27], stream[28], stream[29], stream[30],
            stream[31],
        ]);

        let valid_size = u64::from_le_bytes(stream[8..16].try_into().ok()?);
        if valid_size > data_length || (is_directory && valid_size != data_length) {
            return None;
        }

        // Collect file name from subsequent FileName entries (0xC1)
        let mut name_chars: Vec<u16> = Vec::with_capacity(name_length);
        let mut fname_offset = stream_offset.checked_add(32)?;

        // secondary_count includes stream entry, so remaining = secondary_count - 1
        let name_entries = secondary_count.saturating_sub(1);
        for _ in 0..name_entries {
            let Some(fname_entry) = exfat_entry(data, fname_offset) else {
                break;
            };
            if fname_entry[0] != ENTRY_TYPE_FILENAME {
                break;
            }
            // Each FileName entry has 15 UTF-16 characters at offset 2
            let fname_data = fname_entry.get(2..32)?;
            for chunk in fname_data.chunks(2) {
                if name_chars.len() >= name_length {
                    break;
                }
                let ch = u16::from_le_bytes([chunk[0], chunk.get(1).copied().unwrap_or(0)]);
                if ch == 0 {
                    break;
                }
                name_chars.push(ch);
            }
            fname_offset = fname_offset.checked_add(32)?;
        }

        let name = String::from_utf16_lossy(&name_chars);
        if name.is_empty() || name_chars.len() != name_length {
            return None;
        }

        Some(ExFatFileEntry {
            name,
            is_directory,
            size: data_length,
            valid_size,
            start_cluster,
            no_fat_chain,
            attributes,
            created,
            modified,
            accessed,
        })
    }

    fn parse_dos_timestamp(data: &[u8]) -> Option<i64> {
        let time = u16::from_le_bytes(data.get(..2)?.try_into().ok()?);
        let date = u16::from_le_bytes(data.get(2..4)?.try_into().ok()?);
        let day = u32::from(date & 31);
        let month = u32::from((date >> 5) & 15);
        let year = 1980 + i32::from(date >> 9);
        let seconds = u32::from(time & 31) * 2;
        let minutes = u32::from((time >> 5) & 63);
        let hours = u32::from(time >> 11);
        Some(
            chrono::NaiveDate::from_ymd_opt(year, month, day)?
                .and_hms_opt(hours, minutes, seconds)?
                .and_utc()
                .timestamp(),
        )
    }

    fn timestamp(data: &[u8], ten_ms: u8, utc_offset: u8) -> Option<i64> {
        if ten_ms > 199 {
            return None;
        }
        // A valid offset is a signed seven-bit count of 15-minute intervals.
        // With no recorded offset preserve the recorded wall time as before.
        let quarters = if utc_offset & 0x80 != 0 {
            i64::from(((utc_offset << 1) as i8) >> 1)
        } else {
            0
        };
        let seconds = Self::parse_dos_timestamp(data)? - quarters * 900;
        Some(seconds * 1_000_000_000 + i64::from(ten_ms) * 10_000_000)
    }

    /// Keep each directory's own stream attributes when descending. In
    /// particular, a contiguous directory cannot be reconstructed from its
    /// first cluster alone, since it has no FAT chain.
    fn find_entry(&self, path: &str) -> Result<ExFatFileEntry, VfsError> {
        let normalized = normalize_path(path);
        let mut current = ExFatFileEntry {
            name: String::new(),
            is_directory: true,
            size: 0,
            valid_size: 0,
            start_cluster: self.boot.root_directory_cluster,
            no_fat_chain: false,
            attributes: ATTR_DIRECTORY,
            created: None,
            modified: None,
            accessed: None,
        };
        let mut ancestors = HashSet::new();
        ancestors.insert(current.start_cluster);
        for part in normalized.split('/').filter(|part| !part.is_empty()) {
            let listing = self.directory(&current)?;
            let index = listing
                .by_name
                .get(&part.to_ascii_lowercase())
                .ok_or_else(|| VfsError::NotFound(normalized.clone()))?;
            current = listing.entries[*index].clone();
            if current.is_directory && !ancestors.insert(current.start_cluster) {
                return Err(VfsError::IoError("Cyclic exFAT directory path".into()));
            }
        }
        Ok(current)
    }
}

/// Normalize a VFS path
fn normalize_path(path: &str) -> String {
    if path.is_empty() || path == "/" {
        return "/".to_string();
    }
    let mut result = String::with_capacity(path.len() + 1);
    if !path.starts_with('/') {
        result.push('/');
    }
    result.push_str(path);
    // Remove trailing slash
    while result.len() > 1 && result.ends_with('/') {
        result.pop();
    }
    result
}

// =============================================================================
// FilesystemDriver Implementation
// =============================================================================

impl FilesystemDriver for ExFatDriver {
    fn info(&self) -> &FilesystemInfo {
        &self.info
    }

    fn getattr(&self, path: &str) -> Result<FileAttr, VfsError> {
        let entry = self.find_entry(path)?;
        Ok(FileAttr {
            size: if entry.is_directory { 0 } else { entry.size },
            is_directory: entry.is_directory,
            permissions: if entry.is_directory {
                0o555
            } else if entry.attributes & ATTR_READ_ONLY != 0 {
                0o444
            } else {
                0o644
            },
            nlink: if entry.is_directory { 2 } else { 1 },
            inode: entry.start_cluster as u64,
            modified: entry.modified,
            created: entry.created,
            accessed: entry.accessed,
            ..Default::default()
        })
    }

    fn readdir(&self, path: &str) -> Result<Vec<DirEntry>, VfsError> {
        let listing = self.directory(&self.find_entry(path)?)?;
        Ok(listing
            .entries
            .iter()
            .map(|e| DirEntry {
                name: e.name.clone(),
                is_directory: e.is_directory,
                inode: e.start_cluster as u64,
                file_type: if e.is_directory { 4 } else { 8 },
            })
            .collect())
    }

    fn read(&self, path: &str, offset: u64, size: usize) -> Result<Vec<u8>, VfsError> {
        let entry = self.find_entry(path)?;
        if entry.is_directory {
            return Err(VfsError::NotAFile(path.to_string()));
        }

        let Some(range) = checked_exfat_read_bounds(entry.size, offset, size)? else {
            return Ok(Vec::new());
        };
        self.read_file_range(&entry, range)
    }
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::super::traits::{BlockDevice, BlockReader};
    use super::*;
    use ffx_errors::ContainerError;

    const HEAP: usize = 32 * 512;
    const CLUSTER: usize = 4096;

    struct TestDevice(Vec<u8>);

    impl BlockDevice for TestDevice {
        fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, ContainerError> {
            let data = self.0.get(offset as usize..).unwrap_or_default();
            let count = buf.len().min(data.len());
            buf[..count].copy_from_slice(&data[..count]);
            Ok(count)
        }

        fn size(&self) -> u64 {
            self.0.len() as u64
        }
    }

    impl SeekableBlockDevice for TestDevice {
        fn reader_at(&self, _offset: u64) -> Box<dyn BlockReader> {
            unreachable!()
        }
    }

    fn file_device(contiguous: bool, next: u32) -> ExFatDriver {
        let mut data = create_exfat_boot_sector();
        data.resize(HEAP + 3 * CLUSTER + 3, 0);
        let root = &mut data[HEAP..HEAP + CLUSTER];
        root[0] = ENTRY_TYPE_FILE;
        root[1] = 2;
        root[32] = ENTRY_TYPE_STREAM;
        root[33] = if contiguous {
            STREAM_FLAG_NO_FAT_CHAIN
        } else {
            0
        };
        root[35] = 1;
        root[40..48].copy_from_slice(&(500 * CLUSTER as u64).to_le_bytes());
        root[52..56].copy_from_slice(&3u32.to_le_bytes());
        root[56..64].copy_from_slice(&(500 * CLUSTER as u64).to_le_bytes());
        root[64] = ENTRY_TYPE_FILENAME;
        root[66] = b'x';
        let fat_link = 24 * 512 + 3 * 4;
        data[fat_link..fat_link + 4].copy_from_slice(&next.to_le_bytes());
        let boundary = HEAP + 2 * CLUSTER;
        data[boundary - 3..boundary + 3].copy_from_slice(b"abcdef");
        data[boundary + CLUSTER..].copy_from_slice(b"xyz");
        ExFatDriver::new(Box::new(TestDevice(data)), 0, 0).unwrap()
    }

    fn cluster_start(cluster: usize) -> usize {
        HEAP + (cluster - 2) * CLUSTER
    }

    fn set_fat(data: &mut [u8], cluster: usize, next: u32) {
        let offset = 24 * 512 + cluster * 4;
        data[offset..offset + 4].copy_from_slice(&next.to_le_bytes());
    }

    fn directory_record(
        name: &str,
        cluster: u32,
        length: usize,
        is_dir: bool,
        contiguous: bool,
    ) -> [u8; 96] {
        let mut record = [0; 96];
        record[0] = ENTRY_TYPE_FILE;
        record[1] = 2;
        record[4] = if is_dir { ATTR_DIRECTORY as u8 } else { 0 };
        record[32] = ENTRY_TYPE_STREAM;
        record[33] = if contiguous {
            STREAM_FLAG_NO_FAT_CHAIN
        } else {
            0
        };
        let utf16: Vec<_> = name.encode_utf16().collect();
        assert!(utf16.len() <= 15);
        record[35] = utf16.len() as u8;
        record[40..48].copy_from_slice(&(length as u64).to_le_bytes());
        record[52..56].copy_from_slice(&cluster.to_le_bytes());
        record[56..64].copy_from_slice(&(length as u64).to_le_bytes());
        record[64] = ENTRY_TYPE_FILENAME;
        for (index, unit) in utf16.iter().enumerate() {
            record[66 + index * 2..68 + index * 2].copy_from_slice(&unit.to_le_bytes());
        }
        record
    }

    fn directory_image(contiguous: bool) -> Vec<u8> {
        let mut data = create_exfat_boot_sector();
        data.resize(cluster_start(8), 0);
        // The root runs from cluster 2 to 5. A live directory entry starts
        // in its last slot, with secondaries in the next, nonadjacent cluster.
        data[cluster_start(2)..cluster_start(3)].fill(1);
        let case = directory_record("Case", 3, 2 * CLUSTER, true, contiguous);
        data[cluster_start(3) - 32..cluster_start(3)].copy_from_slice(&case[..32]);
        data[cluster_start(5)..cluster_start(5) + 64].copy_from_slice(&case[32..]);
        set_fat(&mut data, 2, 5);
        set_fat(&mut data, 5, u32::MAX);
        // A directory's second cluster can be contiguous or reached by FAT.
        data[cluster_start(3)..cluster_start(4)].fill(1);
        let second = if contiguous { 4 } else { 6 };
        if !contiguous {
            set_fat(&mut data, 3, second as u32);
        }
        let start = cluster_start(second);
        let log = directory_record("late.log", 7, 5, false, true);
        data[start..start + 96].copy_from_slice(&log);
        data[cluster_start(7)..cluster_start(7) + 5].copy_from_slice(b"alpha");
        data
    }

    fn directory_driver(data: Vec<u8>) -> ExFatDriver {
        ExFatDriver::new(Box::new(TestDevice(data)), 0, 0).unwrap()
    }

    #[test]
    fn directory_traversal_preserves_split_records_and_nested_extents() {
        for contiguous in [true, false] {
            let driver = directory_driver(directory_image(contiguous));
            assert_eq!(driver.readdir("/").unwrap()[0].name, "Case");
            assert_eq!(driver.getattr("/case").unwrap().size, 0);
            assert_eq!(driver.readdir("/case").unwrap()[0].name, "late.log");
            assert_eq!(driver.getattr("/CASE/late.log").unwrap().size, 5);
            assert_eq!(driver.read("/Case/LATE.log", 0, 5).unwrap(), b"alpha");
            assert_eq!(driver.directories.read().len(), 2);
        }
    }

    #[test]
    fn reads_only_initialized_exfat_file_bytes() {
        let valid = cluster_start(4) + 40;
        for (length, expected) in [(2u64, b"al\0\0\0"), (0, b"\0\0\0\0\0")] {
            let mut data = directory_image(true);
            data[valid..valid + 8].copy_from_slice(&length.to_le_bytes());
            let driver = directory_driver(data);
            assert_eq!(driver.read("/Case/late.log", 0, 5).unwrap(), expected);
            assert_eq!(
                driver.read("/Case/late.log", 1, 3).unwrap(),
                &expected[1..4]
            );
            assert_eq!(driver.read("/Case/late.log", 3, 2).unwrap(), [0, 0]);
        }
        let mut data = directory_image(true);
        data[valid..valid + 8].copy_from_slice(&6u64.to_le_bytes());
        assert!(directory_driver(data).read("/Case/late.log", 0, 5).is_err());
    }

    #[test]
    fn file_times_use_separate_offsets_and_hundredths_after_leap_day() {
        let mut data = directory_image(true);
        let entry = &mut data[cluster_start(4)..][..32];
        // 2024-03-01 00:00:00, local time.
        let date = ((44u16 << 9) | (3 << 5) | 1).to_le_bytes();
        for index in [10, 14, 18] {
            entry[index..index + 2].copy_from_slice(&date);
        }
        entry[20..25].copy_from_slice(&[150, 4, 0x84, 0xfc, 0x88]);
        let attr = directory_driver(data).getattr("/Case/late.log").unwrap();
        let midnight = 1_709_251_200_000_000_000i64;
        let hour = 3_600_000_000_000i64;
        assert_eq!(attr.created, Some(midnight - hour + 1_500_000_000));
        assert_eq!(attr.modified, Some(midnight + hour + 40_000_000));
        assert_eq!(attr.accessed, Some(midnight - 2 * hour));
    }

    #[test]
    fn incomplete_directory_chains_are_not_cached_as_complete() {
        for link in [0, 2, u32::MAX, 1002, 0xFFFFFFF7] {
            let mut data = directory_image(false);
            set_fat(&mut data, 2, link);
            let driver = directory_driver(data);
            assert!(driver.readdir("/").is_err());
            assert!(driver.directories.read().is_empty());
        }
        let mut data = directory_image(false);
        data.truncate(cluster_start(5) + 64);
        assert!(directory_driver(data).readdir("/").is_err());

        let mut data = directory_image(false);
        set_fat(&mut data, 3, u32::MAX);
        assert!(directory_driver(data).readdir("/Case").is_err());
    }

    #[test]
    fn directory_end_markers_and_stream_length_bound_traversal() {
        let mut data = directory_image(true);
        data[cluster_start(2)] = ENTRY_TYPE_END;
        set_fat(&mut data, 2, 2);
        assert!(directory_driver(data).readdir("/").unwrap().is_empty());

        let mut data = directory_image(true);
        let length = cluster_start(5) + 24;
        data[length - 16..length - 8].copy_from_slice(&(CLUSTER as u64).to_le_bytes());
        data[length..length + 8].copy_from_slice(&(CLUSTER as u64).to_le_bytes());
        assert!(directory_driver(data).readdir("/Case").unwrap().is_empty());

        let mut data = directory_image(true);
        data[length - 16..length - 8].copy_from_slice(&u64::MAX.to_le_bytes());
        data[length..length + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(directory_driver(data).readdir("/Case").is_err());
    }

    #[test]
    fn directory_and_file_reads_cannot_cross_partition_boundaries() {
        for (outside, root_allowed) in [(5, false), (7, true)] {
            let data = directory_image(true);
            let driver =
                ExFatDriver::new(Box::new(TestDevice(data)), 0, cluster_start(outside) as u64)
                    .unwrap();
            assert_eq!(driver.readdir("/").is_ok(), root_allowed);
            assert!(matches!(
                driver.read("/Case/late.log", 0, 5),
                Err(VfsError::OutOfBounds { .. })
            ));
        }
    }

    #[test]
    fn completely_filled_root_can_end_on_fat_terminator() {
        let mut data = directory_image(true);
        data[cluster_start(5) + 64..cluster_start(6)].fill(1);
        assert_eq!(directory_driver(data).readdir("/").unwrap()[0].name, "Case");
    }

    #[test]
    fn exfat_range_reads_only_intersecting_bytes_of_contiguous_or_chained_files() {
        let contiguous = file_device(true, 0);
        let chained = file_device(false, 5);
        let offset = (CLUSTER - 3) as u64;
        assert_eq!(contiguous.read("/x", offset, 6).unwrap(), b"abcdef");
        assert_eq!(chained.read("/x", offset, 6).unwrap(), b"abcxyz");
        assert_eq!(chained.read("/x", offset + 4, 2).unwrap(), b"yz");
        // The disk ends after "xyz". Missing bytes must never become zeroes.
        assert!(chained.read("/x", offset, 7).is_err());
    }

    #[test]
    fn exfat_range_rejects_missing_cyclic_or_invalid_links_on_the_read_path() {
        for next in [0, 3, u32::MAX, 1003] {
            let driver = file_device(false, next);
            assert!(driver.read("/x", CLUSTER as u64, 1).is_err());
            assert_eq!(driver.read("/x", (CLUSTER - 3) as u64, 3).unwrap(), b"abc");
        }
    }

    // ==================== Boot Sector Parsing ====================

    fn create_exfat_boot_sector() -> Vec<u8> {
        let mut data = vec![0u8; 512];
        // Jump boot code
        data[0] = 0xEB;
        data[1] = 0x76;
        data[2] = 0x90;
        // "EXFAT   " signature at offset 3
        data[3..11].copy_from_slice(EXFAT_SIGNATURE);
        // BytesPerSectorShift = 9 (512 bytes)
        data[108] = 9;
        // SectorsPerClusterShift = 3 (8 sectors = 4096 bytes per cluster)
        data[109] = 3;
        // NumberOfFats = 1
        data[110] = 1;
        // FatOffset = 24 sectors
        data[80..84].copy_from_slice(&24u32.to_le_bytes());
        // FatLength = 8 sectors
        data[84..88].copy_from_slice(&8u32.to_le_bytes());
        // ClusterHeapOffset = 32 sectors
        data[88..92].copy_from_slice(&32u32.to_le_bytes());
        // ClusterCount = 1000
        data[92..96].copy_from_slice(&1000u32.to_le_bytes());
        // RootDirectoryCluster = 2
        data[96..100].copy_from_slice(&2u32.to_le_bytes());
        // VolumeSerialNumber
        data[100..104].copy_from_slice(&0xDEADBEEFu32.to_le_bytes());
        // Boot signature
        data[510] = 0x55;
        data[511] = 0xAA;
        data
    }

    #[test]
    fn test_boot_sector_parse_valid() {
        let data = create_exfat_boot_sector();
        let boot = ExFatBootSector::parse(&data).unwrap();
        assert_eq!(boot.bytes_per_sector, 512);
        assert_eq!(boot.bytes_per_cluster, 4096);
        assert_eq!(boot.cluster_count, 1000);
        assert_eq!(boot.root_directory_cluster, 2);
        assert_eq!(boot.fat_offset, 24);
        assert_eq!(boot.cluster_heap_offset, 32);
        assert_eq!(boot.number_of_fats, 1);
        assert_eq!(boot.volume_serial, 0xDEADBEEF);
    }

    #[test]
    fn test_boot_sector_parse_too_small() {
        let data = vec![0u8; 100];
        let result = ExFatBootSector::parse(&data);
        assert!(result.is_err());
    }

    #[test]
    fn test_boot_sector_parse_wrong_signature() {
        let mut data = create_exfat_boot_sector();
        data[3..11].copy_from_slice(b"NTFS    ");
        let result = ExFatBootSector::parse(&data);
        assert!(result.is_err());
    }

    #[test]
    fn test_boot_sector_parse_bad_boot_sig() {
        let mut data = create_exfat_boot_sector();
        data[510] = 0x00;
        data[511] = 0x00;
        let result = ExFatBootSector::parse(&data);
        assert!(result.is_err());
    }

    #[test]
    fn test_boot_sector_parse_invalid_sector_shift() {
        let mut data = create_exfat_boot_sector();
        data[108] = 8; // Invalid: must be 9-12
        let result = ExFatBootSector::parse(&data);
        assert!(result.is_err());
    }

    #[test]
    fn test_cluster_offset_calculation() {
        let data = create_exfat_boot_sector();
        let boot = ExFatBootSector::parse(&data).unwrap();
        // Cluster 2 is the first data cluster
        // heap_offset = 32 sectors * 512 bytes = 16384
        // cluster 2 offset = 16384 + (2-2) * 4096 = 16384
        assert_eq!(boot.cluster_offset(2).unwrap(), 16384);
        // cluster 3 offset = 16384 + (3-2) * 4096 = 20480
        assert_eq!(boot.cluster_offset(3).unwrap(), 20480);
    }

    #[test]
    fn test_cluster_offset_rejects_reserved_cluster() {
        let data = create_exfat_boot_sector();
        let boot = ExFatBootSector::parse(&data).unwrap();
        let err = boot
            .cluster_offset(1)
            .expect_err("reserved cluster should fail");
        assert!(matches!(err, VfsError::IoError(message) if message.contains("reserved")));
    }

    #[test]
    fn test_cluster_offset_rejects_overflow() {
        let boot = ExFatBootSector {
            bytes_per_sector_shift: 12,
            sectors_per_cluster_shift: 25,
            number_of_fats: 1,
            fat_offset: 0,
            fat_length: 0,
            cluster_heap_offset: u32::MAX,
            cluster_count: u32::MAX,
            root_directory_cluster: 2,
            volume_serial: 0,
            volume_label: None,
            bytes_per_sector: u32::MAX,
            bytes_per_cluster: u32::MAX,
            volume_size: 0,
        };

        let err = boot
            .cluster_offset(u32::MAX)
            .expect_err("overflow should fail");
        assert!(matches!(err, VfsError::IoError(message) if message.contains("overflow")));
    }

    #[test]
    fn test_checked_exfat_capacity_rejects_huge_allocation() {
        assert!(checked_exfat_capacity(usize::MAX, "test").is_err());
    }

    #[test]
    fn test_checked_exfat_read_bounds_handles_eof_and_zero_size() {
        assert_eq!(checked_exfat_read_bounds(128, 128, 16).unwrap(), None);
        assert_eq!(checked_exfat_read_bounds(128, 0, 0).unwrap(), None);
    }

    #[test]
    fn test_checked_exfat_read_bounds_rejects_offset_past_eof() {
        let err = checked_exfat_read_bounds(128, 129, 16).unwrap_err();
        assert!(matches!(
            err,
            VfsError::OutOfBounds {
                offset: 129,
                size: 16
            }
        ));
    }

    #[test]
    fn test_checked_exfat_read_bounds_clamps_to_remaining() {
        let range = checked_exfat_read_bounds(128, 120, 16).unwrap().unwrap();

        assert_eq!(range, 120..128);
    }

    #[test]
    fn test_checked_exfat_read_bounds_rejects_huge_offset_conversion() {
        let Some(offset) = (usize::MAX as u64).checked_add(1) else {
            return;
        };

        let err = checked_exfat_read_bounds(u64::MAX, offset, 16)
            .expect_err("offset beyond usize should fail");

        assert!(
            matches!(err, VfsError::IoError(message) if message.contains("does not fit in usize"))
        );
    }

    #[test]
    fn test_exfat_entry_rejects_overflowing_offset() {
        assert!(exfat_entry(&[0u8; 32], usize::MAX).is_none());
    }

    #[test]
    fn test_exfat_entry_requires_full_directory_entry() {
        assert!(exfat_entry(&[0u8; 31], 0).is_none());
        assert!(exfat_entry(&[0u8; 32], 0).is_some());
    }

    // ==================== Volume Label ====================

    #[test]
    fn test_find_volume_label_present() {
        let mut data = vec![0u8; 512];
        // Volume Label entry (0x83)
        data[0] = ENTRY_TYPE_VOLUME_LABEL;
        data[1] = 4; // 4 characters
                     // "TEST" in UTF-16LE
        data[2] = b'T';
        data[3] = 0;
        data[4] = b'E';
        data[5] = 0;
        data[6] = b'S';
        data[7] = 0;
        data[8] = b'T';
        data[9] = 0;

        let label = ExFatDriver::find_volume_label(&data);
        assert_eq!(label, Some("TEST".to_string()));
    }

    #[test]
    fn test_find_volume_label_absent() {
        let data = vec![0u8; 512]; // All zeros = end of entries
        let label = ExFatDriver::find_volume_label(&data);
        assert_eq!(label, None);
    }

    // ==================== DOS Timestamp Parsing ====================

    #[test]
    fn test_parse_dos_timestamp_zero() {
        let data = [0u8; 4];
        assert_eq!(ExFatDriver::parse_dos_timestamp(&data), None);
    }

    #[test]
    fn test_parse_dos_timestamp_valid() {
        // 2024-01-15 10:30:00
        // Date: day=15, month=1, year=2024-1980=44 → (44<<9)|(1<<5)|15 = 0x5835
        // Time: seconds=0/2=0, minutes=30, hours=10 → (10<<11)|(30<<5)|0 = 0x53C0
        let time_bytes = 0x53C0u16.to_le_bytes();
        let date_bytes = 0x5835u16.to_le_bytes();
        let data = [time_bytes[0], time_bytes[1], date_bytes[0], date_bytes[1]];
        let result = ExFatDriver::parse_dos_timestamp(&data);
        assert!(result.is_some());
        // Just verify it produces a positive number
        assert!(result.unwrap() > 0);
    }

    #[test]
    fn test_parse_dos_timestamp_rejects_invalid_date_fields() {
        // Nonzero time with a zero day used to underflow day - 1.
        let zero_day = [0x01, 0x00, 0x20, 0x58];
        assert_eq!(ExFatDriver::parse_dos_timestamp(&zero_day), None);

        // Month 13 is not valid in DOS date encoding.
        let bad_month_date = ((44u16 << 9) | (13u16 << 5) | 15u16).to_le_bytes();
        let time = 0x53C0u16.to_le_bytes();
        let bad_month = [time[0], time[1], bad_month_date[0], bad_month_date[1]];
        assert_eq!(ExFatDriver::parse_dos_timestamp(&bad_month), None);
    }

    // ==================== Path Normalization ====================

    #[test]
    fn test_normalize_path_root() {
        assert_eq!(normalize_path("/"), "/");
        assert_eq!(normalize_path(""), "/");
    }

    #[test]
    fn test_normalize_path_no_leading_slash() {
        assert_eq!(normalize_path("dir/file.txt"), "/dir/file.txt");
    }

    #[test]
    fn test_normalize_path_trailing_slash() {
        assert_eq!(normalize_path("/dir/"), "/dir");
    }

    #[test]
    fn test_normalize_path_already_normalized() {
        assert_eq!(normalize_path("/dir/file.txt"), "/dir/file.txt");
    }

    // ==================== Directory Entry Constants ====================

    #[test]
    fn test_entry_type_constants() {
        assert_eq!(ENTRY_TYPE_END, 0x00);
        assert_eq!(ENTRY_TYPE_FILE, 0x85);
        assert_eq!(ENTRY_TYPE_STREAM, 0xC0);
        assert_eq!(ENTRY_TYPE_FILENAME, 0xC1);
        assert_eq!(ENTRY_TYPE_VOLUME_LABEL, 0x83);
    }

    #[test]
    fn test_attribute_flags() {
        assert_eq!(ATTR_DIRECTORY, 0x10);
        assert_eq!(ATTR_READ_ONLY, 0x01);
        assert_eq!(ATTR_HIDDEN, 0x02);
        assert_eq!(ATTR_SYSTEM, 0x04);
        assert_eq!(ATTR_ARCHIVE, 0x20);
    }
}
