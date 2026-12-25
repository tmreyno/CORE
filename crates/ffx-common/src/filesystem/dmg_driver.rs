// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! # DMG (Apple Disk Image) Driver
//!
//! Provides support for reading macOS DMG files by:
//! 1. Parsing the DMG container format using `apple-dmg`
//! 2. Decompressing partition data (UDIF format with zlib/bzip2/LZFSE)
//! 3. Exposing the raw partition as a `SeekableBlockDevice` for HFS+ parsing
//!
//! ## DMG Structure
//! ```text
//! ┌─────────────────────────────────────────────────────────────┐
//! │                    DMG Container (UDIF)                     │
//! ├─────────────────────────────────────────────────────────────┤
//! │  Compressed Blocks (zlib, bzip2, LZFSE, or raw)             │
//! │  ┌─────────────────────────────────────────────────────────┐│
//! │  │ Partition 0: Driver (usually)                           ││
//! │  │ Partition 1: HFS+ Filesystem                            ││
//! │  │ Partition 2: (optional)                                 ││
//! │  └─────────────────────────────────────────────────────────┘│
//! ├─────────────────────────────────────────────────────────────┤
//! │  XML Plist (partition table, block maps)                    │
//! │  Koly Trailer (512 bytes at EOF)                            │
//! └─────────────────────────────────────────────────────────────┘
//! ```
//!
//! ## Usage
//! ```rust
//! use ffx_common::filesystem::DmgDriver;
//! # let dir = tempfile::tempdir().unwrap();
//! # let path = dir.path().join("sample.dmg");
//! # let mut writer = apple_dmg::DmgWriter::create(&path).unwrap();
//! # writer.add_partition("Example", &[42; 512]).unwrap();
//! # writer.finish().unwrap();
//! let dmg = DmgDriver::open(path).unwrap();
//! assert_eq!(dmg.partition_count(), 1);
//! let device = dmg.partition_device(0).unwrap();
//! let mut sector = [0; 512];
//! assert_eq!(device.read_at(0, &mut sector).unwrap(), 512);
//! assert_eq!(sector, [42; 512]);
//! ```

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, RwLock};

use apple_dmg::DmgReader;

use super::traits::{BlockDevice, BlockReader, SeekableBlockDevice};
use crate::vfs::VfsError;
use ffx_errors::ContainerError;

const DMG_SECTOR_SIZE: u64 = 512;

// =============================================================================
// DMG Driver
// =============================================================================

/// DMG container reader
///
/// Wraps `apple-dmg` to provide partition access for forensic analysis.
pub struct DmgDriver {
    /// Path to the DMG file
    path: String,
    /// Partition names
    partition_names: Vec<String>,
    /// Partition data cache (decompressed on demand)
    /// Using RwLock for interior mutability since decompression is expensive
    partition_cache: RwLock<Vec<Option<Vec<u8>>>>,
    /// DMG reader (needs mutable access for reading)
    reader: RwLock<DmgReader<BufReader<File>>>,
}

impl DmgDriver {
    /// Check if a DMG file is encrypted by reading the v2 header magic.
    ///
    /// Encrypted DMGs start with the `encrcdsa` magic (0x656E6372 63647361)
    /// at offset 0. This is a quick header check that doesn't require
    /// parsing the full DMG structure.
    pub fn is_encrypted<P: AsRef<Path>>(path: P) -> bool {
        // "encrcdsa" in big-endian = 0x656E637263647361
        const ENCRYPTED_MAGIC: [u8; 8] = [0x65, 0x6E, 0x63, 0x72, 0x63, 0x64, 0x73, 0x61];

        let Ok(mut file) = File::open(path.as_ref()) else {
            return false;
        };
        let mut header = [0u8; 8];
        if file.read_exact(&mut header).is_err() {
            return false;
        }
        header == ENCRYPTED_MAGIC
    }

    /// Open a DMG file
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, VfsError> {
        let path_str = path.as_ref().to_string_lossy().to_string();

        let reader = DmgReader::open(path.as_ref())
            .map_err(|e| VfsError::IoError(format!("Failed to open DMG: {}", e)))?;

        // Extract partition names from plist
        let plist = reader.plist();
        let partition_names: Vec<String> = plist
            .partitions()
            .iter()
            .enumerate()
            .map(|(i, p)| {
                // Use the partition name, or fall back to index
                if p.name.is_empty() {
                    format!("Partition_{}", i)
                } else {
                    p.name.clone()
                }
            })
            .collect();

        let num_partitions = partition_names.len();

        Ok(Self {
            path: path_str,
            partition_names,
            partition_cache: RwLock::new(vec![None; num_partitions]),
            reader: RwLock::new(reader),
        })
    }

    /// Get the path to the DMG file
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Get the number of partitions
    pub fn partition_count(&self) -> usize {
        self.partition_names.len()
    }

    /// Get partition names
    pub fn partitions(&self) -> &[String] {
        &self.partition_names
    }

    /// Get partition info
    pub fn partition_info(&self, index: usize) -> Option<DmgPartitionInfo> {
        if index >= self.partition_names.len() {
            return None;
        }

        let reader = self.reader.read().ok()?;
        let plist = reader.plist();

        if index >= plist.partitions().len() {
            return None;
        }

        let partition = &plist.partitions()[index];

        // Get size from table if available
        let size = partition
            .table()
            .ok()
            .and_then(|t| checked_dmg_partition_size(t.sector_count))
            .unwrap_or(0);

        Some(DmgPartitionInfo {
            index,
            name: self.partition_names[index].clone(),
            size,
        })
    }

    /// Find the main HFS+ partition (usually the largest one)
    pub fn find_hfs_partition(&self) -> Option<usize> {
        let reader = self.reader.read().ok()?;
        let plist = reader.plist();

        // Look for partition with "Apple_HFS" or similar in name
        for (i, name) in self.partition_names.iter().enumerate() {
            let name_lower = name.to_lowercase();
            if name_lower.contains("apple_hfs")
                || name_lower.contains("hfs")
                || name_lower.contains("apple hfs")
            {
                return Some(i);
            }
        }

        // Fallback: find the largest partition (usually the HFS+ one)
        let mut largest_idx = 0;
        let mut largest_size = 0u64;

        for (i, partition) in plist.partitions().iter().enumerate() {
            if let Ok(table) = partition.table() {
                let Some(size) = checked_dmg_partition_size(table.sector_count) else {
                    continue;
                };

                if size > largest_size {
                    largest_size = size;
                    largest_idx = i;
                }
            }
        }

        if largest_size > 0 {
            Some(largest_idx)
        } else {
            None
        }
    }

    /// Get decompressed partition data
    ///
    /// This decompresses the entire partition into memory.
    /// For large DMGs, this may use significant memory.
    pub fn partition_data(&self, index: usize) -> Result<Vec<u8>, VfsError> {
        // Check cache first
        {
            let cache = self
                .partition_cache
                .read()
                .map_err(|_| VfsError::Internal("Cache lock poisoned".to_string()))?;

            if let Some(Some(data)) = cache.get(index) {
                tracing::debug!(
                    "DMG partition {} - using cached data ({} bytes)",
                    index,
                    data.len()
                );
                return Ok(data.clone());
            }
        }

        tracing::debug!("DMG partition {} - decompressing (not in cache)...", index);
        let decompress_start = std::time::Instant::now();

        // Decompress partition
        let data = {
            let mut reader = self
                .reader
                .write()
                .map_err(|_| VfsError::Internal("Reader lock poisoned".to_string()))?;

            reader.partition_data(index).map_err(|e| {
                VfsError::IoError(format!("Failed to decompress partition {}: {}", index, e))
            })?
        };

        tracing::debug!(
            "DMG partition {} - decompressed {} bytes in {:.2}s",
            index,
            data.len(),
            decompress_start.elapsed().as_secs_f32()
        );

        // Cache the result
        {
            let mut cache = self
                .partition_cache
                .write()
                .map_err(|_| VfsError::Internal("Cache lock poisoned".to_string()))?;

            if index < cache.len() {
                cache[index] = Some(data.clone());
            }
        }

        Ok(data)
    }

    /// Get a block device for a partition
    ///
    /// Returns a `SeekableBlockDevice` that can be used with filesystem drivers.
    pub fn partition_device(&self, index: usize) -> Result<Box<dyn SeekableBlockDevice>, VfsError> {
        let data = self.partition_data(index)?;
        Ok(Box::new(MemoryBlockDevice::new(data)))
    }
}

fn checked_dmg_partition_size(sector_count: u64) -> Option<u64> {
    sector_count.checked_mul(DMG_SECTOR_SIZE)
}

/// Information about a DMG partition
#[derive(Debug, Clone)]
pub struct DmgPartitionInfo {
    /// Partition index
    pub index: usize,
    /// Partition name
    pub name: String,
    /// Partition size in bytes
    pub size: u64,
}

// =============================================================================
// Memory Block Device
// =============================================================================

/// A block device backed by in-memory data
///
/// Used to wrap decompressed DMG partition data for filesystem drivers.
pub struct MemoryBlockDevice {
    data: Arc<Vec<u8>>,
}

impl MemoryBlockDevice {
    /// Create a new memory block device from data
    pub fn new(data: Vec<u8>) -> Self {
        Self {
            data: Arc::new(data),
        }
    }

    /// Create from existing Arc'd data
    pub fn from_arc(data: Arc<Vec<u8>>) -> Self {
        Self { data }
    }
}

impl BlockDevice for MemoryBlockDevice {
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<usize, ContainerError> {
        let Some(offset) = usize::try_from(offset).ok() else {
            return Ok(0);
        };

        if offset >= self.data.len() {
            return Ok(0);
        }

        let end = offset.saturating_add(buf.len()).min(self.data.len());
        let to_read = end - offset;

        buf[..to_read].copy_from_slice(&self.data[offset..end]);

        Ok(to_read)
    }

    fn size(&self) -> u64 {
        self.data.len() as u64
    }
}

impl SeekableBlockDevice for MemoryBlockDevice {
    fn reader_at(&self, offset: u64) -> Box<dyn BlockReader> {
        Box::new(MemoryBlockReader {
            data: Arc::clone(&self.data),
            position: usize::try_from(offset).unwrap_or(usize::MAX),
        })
    }
}

/// Reader for memory block device
struct MemoryBlockReader {
    data: Arc<Vec<u8>>,
    position: usize,
}

impl Read for MemoryBlockReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.position >= self.data.len() {
            return Ok(0);
        }

        let end = self.position.saturating_add(buf.len()).min(self.data.len());
        let to_read = end - self.position;

        buf[..to_read].copy_from_slice(&self.data[self.position..end]);
        self.position += to_read;

        Ok(to_read)
    }
}

impl Seek for MemoryBlockReader {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let new_pos = match pos {
            SeekFrom::Start(offset) => usize::try_from(offset).map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "DMG memory seek offset too large",
                )
            })?,
            SeekFrom::End(offset) => checked_memory_seek_position(self.data.len(), offset)?,
            SeekFrom::Current(offset) => checked_memory_seek_position(self.position, offset)?,
        };

        self.position = new_pos;
        u64::try_from(self.position).map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "DMG memory seek offset does not fit in u64",
            )
        })
    }
}

impl BlockReader for MemoryBlockReader {}

fn checked_memory_seek_position(base: usize, delta: i64) -> std::io::Result<usize> {
    if delta >= 0 {
        let delta = usize::try_from(delta).map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "DMG memory seek offset too large",
            )
        })?;
        base.checked_add(delta).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "DMG memory seek overflow")
        })
    } else {
        let delta = usize::try_from(delta.unsigned_abs()).map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "DMG memory seek offset too large",
            )
        })?;
        base.checked_sub(delta).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "DMG memory seek before start",
            )
        })
    }
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_checked_dmg_partition_size_converts_sectors_to_bytes() {
        assert_eq!(checked_dmg_partition_size(4), Some(2048));
    }

    #[test]
    fn test_checked_dmg_partition_size_rejects_overflow() {
        assert_eq!(checked_dmg_partition_size(u64::MAX), None);
    }

    #[test]
    fn test_memory_block_device() {
        let data = vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        let device = MemoryBlockDevice::new(data);

        assert_eq!(device.size(), 10);

        let mut buf = [0u8; 4];
        let read = device.read_at(2, &mut buf).unwrap();
        assert_eq!(read, 4);
        assert_eq!(buf, [2, 3, 4, 5]);
    }

    #[test]
    fn test_memory_block_device_eof() {
        let data = vec![0, 1, 2, 3, 4];
        let device = MemoryBlockDevice::new(data);

        let mut buf = [0u8; 10];
        let read = device.read_at(3, &mut buf).unwrap();
        assert_eq!(read, 2); // Only 2 bytes available
        assert_eq!(&buf[..2], [3, 4]);
    }

    #[test]
    fn test_memory_block_device_past_eof() {
        let data = vec![0, 1, 2];
        let device = MemoryBlockDevice::new(data);

        let mut buf = [0u8; 4];
        let read = device.read_at(100, &mut buf).unwrap();
        assert_eq!(read, 0);
    }

    #[test]
    fn test_memory_block_device_large_offset_returns_zero() {
        let data = vec![0, 1, 2];
        let device = MemoryBlockDevice::new(data);

        let mut buf = [0u8; 4];
        let read = device.read_at(u64::MAX, &mut buf).unwrap();
        assert_eq!(read, 0);
    }

    #[test]
    fn test_memory_block_reader() {
        let data = vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        let device = MemoryBlockDevice::new(data);

        let mut reader = device.reader_at(0);

        let mut buf = [0u8; 3];
        reader.read_exact(&mut buf).unwrap();
        assert_eq!(buf, [0, 1, 2]);

        reader.read_exact(&mut buf).unwrap();
        assert_eq!(buf, [3, 4, 5]);

        // Seek to position 8
        reader.seek(SeekFrom::Start(8)).unwrap();
        reader.read_exact(&mut buf[..2]).unwrap();
        assert_eq!(&buf[..2], [8, 9]);
    }

    #[test]
    fn test_memory_block_reader_large_start_returns_eof() {
        let data = vec![0, 1, 2, 3];
        let device = MemoryBlockDevice::new(data);
        let mut reader = device.reader_at(u64::MAX);

        let mut buf = [0u8; 2];
        let read = reader.read(&mut buf).unwrap();
        assert_eq!(read, 0);
    }

    #[test]
    fn test_memory_block_reader_seek_rejects_before_start() {
        let device = MemoryBlockDevice::new(vec![0, 1, 2, 3]);
        let mut reader = device.reader_at(0);

        assert!(reader.seek(SeekFrom::Current(-1)).is_err());
        assert!(reader.seek(SeekFrom::End(-5)).is_err());
    }

    #[test]
    fn test_checked_memory_seek_position_rejects_overflow() {
        assert!(checked_memory_seek_position(usize::MAX, 1).is_err());
    }

    #[test]
    fn test_checked_memory_seek_position_allows_valid_offsets() {
        assert_eq!(checked_memory_seek_position(10, -4).unwrap(), 6);
        assert_eq!(checked_memory_seek_position(10, 4).unwrap(), 14);
    }
}
