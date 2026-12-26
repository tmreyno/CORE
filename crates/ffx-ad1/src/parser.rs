// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! # AD1 Parser Implementation
//!
//! ## Section Brief
//! Low-level parsing and session management for AD1 containers:
//!
//! ### Session Management
//! - `Session` - Stateful parser with file handles and decompression cache
//! - `CacheEntry` - LRU cache entry for decompressed data
//!
//! ### Header Parsing
//! - `read_segment_header()` - Parse segment header from file
//! - `read_logical_header()` - Parse logical header from file
//!
//! ### Item Parsing
//! - `read_item()` - Parse file/folder item structure
//! - `read_metadata()` - Parse item metadata chain
//!
//! ### Data Decompression
//! - `read_file_data()` - Decompress file content (zlib)
//! - `get_decompressed_data()` - LRU-cached decompression
//! - `decompress_parallel()` - Parallel chunk decompression (rayon)
//!
//! ### Verification & Extraction
//! - `verify_item_with_progress()` - Verify stored hashes
//! - `extract_item_with_progress()` - Extract to filesystem

use rayon::prelude::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing::{debug, instrument, trace};

use super::types::*;
use super::utils::*;
use ffx_common::hash::{compute_hash, HashAlgorithm};
use ffx_errors::ContainerError;

// =============================================================================
// Item Structure Offsets
// =============================================================================
// AD1 Item record layout (relative to item start):
//   0x00: next_item_addr (u64)
//   0x08: first_child_addr (u64)
//   0x10: first_metadata_addr (u64)
//   0x18: zlib_metadata_addr (u64)
//   0x20: decompressed_size (u64)
//   0x28: item_type (u32)
//   0x2C: name_length (u32)
//   0x30: name_bytes (variable)

/// Offset to first child item address
const ITEM_FIRST_CHILD_OFFSET: u64 = 0x08;
/// Offset to first metadata address
const ITEM_FIRST_METADATA_OFFSET: u64 = 0x10;
/// Offset to zlib metadata address
const ITEM_ZLIB_METADATA_OFFSET: u64 = 0x18;
/// Offset to decompressed size
const ITEM_DECOMPRESSED_SIZE_OFFSET: u64 = 0x20;
/// Offset to item type
const ITEM_TYPE_OFFSET: u64 = 0x28;
/// Offset to name length
const ITEM_NAME_LENGTH_OFFSET: u64 = 0x2C;
/// Offset to name bytes (variable length)
const ITEM_NAME_OFFSET: u64 = 0x30;

// =============================================================================
// Metadata Structure Offsets
// =============================================================================
// AD1 Metadata record layout (relative to metadata start):
//   0x00: next_metadata_addr (u64)
//   0x08: category (u32)
//   0x0C: key (u32)
//   0x10: data_length (u32)
//   0x14: data (variable)

/// Offset to metadata category
const METADATA_CATEGORY_OFFSET: u64 = 0x08;
/// Offset to metadata key
const METADATA_KEY_OFFSET: u64 = 0x0C;
/// Offset to metadata data length
const METADATA_DATA_LENGTH_OFFSET: u64 = 0x10;
/// Offset to metadata data bytes
const METADATA_DATA_OFFSET: u64 = 0x14;

// =============================================================================
// Zlib Chunk Address Table
// =============================================================================
/// Size of each address entry in the zlib chunk table
const ZLIB_CHUNK_ADDR_SIZE: u64 = 0x08;

// =============================================================================
// Types
// =============================================================================

/// Parameters for verify_item_with_progress to reduce argument count
pub(crate) struct VerifyParams<'a, F> {
    pub algorithm: HashAlgorithm,
    pub out: &'a mut Vec<VerifyEntry>,
    pub current: &'a mut u64,
    pub total: u64,
    pub progress_callback: &'a mut F,
}

// =============================================================================
// Cache Types
// =============================================================================

/// LRU cache entry with access counter
#[derive(Clone)]
pub(crate) struct CacheEntry {
    pub data: Arc<Vec<u8>>,
    pub access_count: u32,
}

/// A failed pointer-table read has no known block. Carry block locations
/// separately so verification never has to parse a formatted diagnostic.
#[derive(Debug)]
struct RangeFailure {
    error: ContainerError,
    block: Option<BlockFailure>,
}

#[derive(Debug)]
struct BlockFailure {
    logical_offset: u64,
    file_offset: u64,
    reason: String,
}

impl From<ContainerError> for RangeFailure {
    fn from(error: ContainerError) -> Self {
        Self { error, block: None }
    }
}

// Manual Debug impl for Session since File doesn't impl Debug
impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("segment_count", &self.segment_header.segment_number)
            .field(
                "file_count",
                &self.files.iter().filter(|f| f.is_some()).count(),
            )
            .field("missing_segments", &self.missing_segments)
            .field("item_count", &self.item_counter)
            .field("root_items", &self.root_items.len())
            .field("cache_size", &self.cache.len())
            .finish()
    }
}

/// AD1 parsing session - manages file handles, caching, and parsing state
pub(crate) struct Session {
    pub segment_header: SegmentHeader,
    pub logical_header: LogicalHeader,
    /// Segment files - Some(file) if available, None if segment is missing
    pub files: Vec<Option<File>>,
    pub file_sizes: Vec<u64>,
    pub item_counter: u64,
    pub root_items: Vec<Item>,
    cache: HashMap<u64, CacheEntry>,
    /// LRU order tracking - uses VecDeque for O(1) front removal
    cache_order: VecDeque<u64>,
    /// List of missing segment indices (1-based)
    pub missing_segments: Vec<u32>,
}

impl Session {
    /// Open an AD1 container and parse its structure
    /// This is lenient - it will open even if some segments are missing,
    /// allowing navigation of whatever data is available
    #[instrument(skip_all, fields(path))]
    pub fn open(path: &str) -> Result<Self, ContainerError> {
        debug!(path, "Opening AD1 session");
        // Use lenient validation - only check format, not segments
        validate_ad1(path, false)?;
        let mut header_file = File::open(path).map_err(|e| {
            ContainerError::IoError(format!("Failed to open AD1 file '{path}': {e}"))
        })?;
        let segment_header = read_segment_header(&mut header_file)?;
        let logical_header = read_logical_header(&mut header_file)?;

        debug!(
            segment_count = segment_header.segment_number,
            first_item_addr = logical_header.first_item_addr,
            "AD1 headers parsed"
        );

        let mut files = Vec::new();
        let mut file_sizes = Vec::new();
        let mut missing_segments = Vec::new();

        for index in 1..=segment_header.segment_number {
            let segment_path = build_segment_path(path, index);
            trace!(index, segment_path, "Opening segment");

            match File::open(&segment_path) {
                Ok(mut file) => {
                    let size = file.seek(SeekFrom::End(0)).map_err(|e| {
                        ContainerError::IoError(format!(
                            "Failed to seek segment '{segment_path}': {e}"
                        ))
                    })?;
                    let data_size = size.saturating_sub(AD1_LOGICAL_MARGIN);
                    file.seek(SeekFrom::Start(0)).map_err(|e| {
                        ContainerError::IoError(format!(
                            "Failed to rewind segment '{segment_path}': {e}"
                        ))
                    })?;
                    files.push(Some(file));
                    file_sizes.push(data_size);
                }
                Err(_) => {
                    // Segment is missing - track it but continue
                    debug!(
                        index,
                        segment_path, "Segment missing, continuing with available data"
                    );
                    missing_segments.push(index);
                    files.push(None);
                    file_sizes.push(0);
                }
            }
        }

        // Need at least the first segment to read the tree structure
        if files.is_empty() || files[0].is_none() {
            return Err(ContainerError::SegmentError(
                "First segment is required to read container structure".to_string(),
            ));
        }

        if !missing_segments.is_empty() {
            debug!(missing = ?missing_segments, "Some segments missing, data may be incomplete");
        }

        let mut session = Session {
            segment_header,
            logical_header,
            files,
            file_sizes,
            item_counter: 0,
            root_items: Vec::new(),
            cache: HashMap::with_capacity(CACHE_SIZE),
            cache_order: VecDeque::with_capacity(CACHE_SIZE),
            missing_segments,
        };

        let root_items = session.read_item_chain(session.logical_header.first_item_addr)?;
        debug!(root_item_count = root_items.len(), "Parsed root items");
        session.root_items = root_items;

        Ok(session)
    }

    /// Open an AD1 container in lazy mode - only opens files and parses headers
    /// Does NOT parse the item tree - use read_children_lazy() for on-demand loading
    /// This is much faster for large containers as it avoids loading everything into memory
    #[instrument(skip_all, fields(path))]
    pub fn open_lazy(path: &str) -> Result<Self, ContainerError> {
        debug!(path, "Opening AD1 session (lazy mode)");
        // Use lenient validation - only check format, not segments
        validate_ad1(path, false)?;
        let mut header_file = File::open(path).map_err(|e| {
            ContainerError::IoError(format!("Failed to open AD1 file '{path}': {e}"))
        })?;
        let segment_header = read_segment_header(&mut header_file)?;
        let logical_header = read_logical_header(&mut header_file)?;

        debug!(
            segment_count = segment_header.segment_number,
            first_item_addr = logical_header.first_item_addr,
            "AD1 headers parsed (lazy)"
        );

        let mut files = Vec::new();
        let mut file_sizes = Vec::new();
        let mut missing_segments = Vec::new();

        for index in 1..=segment_header.segment_number {
            let segment_path = build_segment_path(path, index);
            trace!(index, segment_path, "Opening segment");

            match File::open(&segment_path) {
                Ok(mut file) => {
                    let size = file.seek(SeekFrom::End(0)).map_err(|e| {
                        ContainerError::IoError(format!(
                            "Failed to seek segment '{segment_path}': {e}"
                        ))
                    })?;
                    let data_size = size.saturating_sub(AD1_LOGICAL_MARGIN);
                    file.seek(SeekFrom::Start(0)).map_err(|e| {
                        ContainerError::IoError(format!(
                            "Failed to rewind segment '{segment_path}': {e}"
                        ))
                    })?;
                    files.push(Some(file));
                    file_sizes.push(data_size);
                }
                Err(_) => {
                    // Segment is missing - track it but continue
                    debug!(
                        index,
                        segment_path, "Segment missing, continuing with available data"
                    );
                    missing_segments.push(index);
                    files.push(None);
                    file_sizes.push(0);
                }
            }
        }

        // Need at least the first segment to read the tree structure
        if files.is_empty() || files[0].is_none() {
            return Err(ContainerError::SegmentError(
                "First segment is required to read container structure".to_string(),
            ));
        }

        if !missing_segments.is_empty() {
            debug!(missing = ?missing_segments, "Some segments missing, data may be incomplete");
        }

        let session = Session {
            segment_header,
            logical_header,
            files,
            file_sizes,
            item_counter: 0,
            root_items: Vec::new(), // Not populated in lazy mode
            cache: HashMap::with_capacity(CACHE_SIZE),
            cache_order: VecDeque::with_capacity(CACHE_SIZE),
            missing_segments,
        };

        Ok(session)
    }

    /// Get the first item address from the logical header
    pub fn first_item_addr(&self) -> u64 {
        self.logical_header.first_item_addr
    }

    /// Read immediate children at a given address without recursing into grandchildren
    /// This is the key method for lazy/on-demand loading
    /// Returns items with empty children vectors - use first_child_addr for subsequent loading
    pub fn read_children_lazy(&mut self, offset: u64) -> Result<Vec<Item>, ContainerError> {
        let mut items = Vec::new();
        let mut next_addr = offset;

        while next_addr != 0 {
            match self.read_item_shallow(next_addr, false) {
                Ok((item, next, _)) => {
                    items.push(item);
                    next_addr = next;
                }
                Err(e) => {
                    if items.is_empty() {
                        return Err(ContainerError::ParseError(e));
                    }
                    debug!(
                        "Stopping lazy item chain at offset 0x{:x}: {}",
                        next_addr, e
                    );
                    break;
                }
            }
        }
        Ok(items)
    }

    /// Read a single item without recursing into children
    /// Return both links so verification can walk children without retaining
    /// the full tree. Browsing can still show entries with missing metadata.
    fn read_item_shallow(
        &mut self,
        offset: u64,
        verifying: bool,
    ) -> Result<(Item, u64, u64), String> {
        // Read core item fields
        let next_item_addr = self
            .read_u64(offset)
            .map_err(|e| format!("Failed to read next_item_addr at 0x{:x}: {}", offset, e))?;
        let first_child_offset = checked_ad1_offset(offset, ITEM_FIRST_CHILD_OFFSET)
            .ok_or_else(|| format!("first_child_addr offset overflow at 0x{:x}", offset))?;
        let first_child_addr = self.read_u64(first_child_offset).map_err(|e| {
            format!(
                "Failed to read first_child_addr at 0x{:x}: {}",
                first_child_offset, e
            )
        })?;
        let first_metadata_offset = checked_ad1_offset(offset, ITEM_FIRST_METADATA_OFFSET)
            .ok_or_else(|| format!("first_metadata_addr offset overflow at 0x{:x}", offset))?;
        let first_metadata_addr = self.read_u64(first_metadata_offset).map_err(|e| {
            format!(
                "Failed to read first_metadata_addr at 0x{:x}: {}",
                first_metadata_offset, e
            )
        })?;
        let zlib_metadata_offset = checked_ad1_offset(offset, ITEM_ZLIB_METADATA_OFFSET)
            .ok_or_else(|| format!("zlib_metadata_addr offset overflow at 0x{:x}", offset))?;
        let zlib_metadata_addr = self.read_u64(zlib_metadata_offset).map_err(|e| {
            format!(
                "Failed to read zlib_metadata_addr at 0x{:x}: {}",
                zlib_metadata_offset, e
            )
        })?;
        let decompressed_size_offset = checked_ad1_offset(offset, ITEM_DECOMPRESSED_SIZE_OFFSET)
            .ok_or_else(|| format!("decompressed_size offset overflow at 0x{:x}", offset))?;
        let decompressed_size = self.read_u64(decompressed_size_offset).map_err(|e| {
            format!(
                "Failed to read decompressed_size at 0x{:x}: {}",
                decompressed_size_offset, e
            )
        })?;
        let item_type_offset = checked_ad1_offset(offset, ITEM_TYPE_OFFSET)
            .ok_or_else(|| format!("item_type offset overflow at 0x{:x}", offset))?;
        let item_type = self.read_u32(item_type_offset).map_err(|e| {
            format!(
                "Failed to read item_type at 0x{:x}: {}",
                item_type_offset, e
            )
        })?;
        let name_length_offset = checked_ad1_offset(offset, ITEM_NAME_LENGTH_OFFSET)
            .ok_or_else(|| format!("name_length offset overflow at 0x{:x}", offset))?;
        let name_length_raw = self.read_u32(name_length_offset).map_err(|e| {
            format!(
                "Failed to read name_length at 0x{:x}: {}",
                name_length_offset, e
            )
        })?;
        let name_length = checked_ad1_length(name_length_raw)
            .ok_or_else(|| format!("name_length too large: {}", name_length_raw))?;
        if verifying && name_length > 32 * 1024 {
            return Err(format!(
                "Oversized AD1 item name at logical offset {offset}"
            ));
        }
        let name_offset = checked_ad1_offset(offset, ITEM_NAME_OFFSET)
            .ok_or_else(|| format!("name offset overflow at 0x{:x}", offset))?;
        let name_bytes = self
            .read_bytes(name_offset, name_length)
            .map_err(|e| format!("Failed to read name at 0x{:x}: {}", name_offset, e))?;
        let mut name = bytes_to_string(&name_bytes, false);
        name = name.replace('/', "_");

        // Try to read metadata - gracefully handle missing segments
        let metadata = if first_metadata_addr != 0 {
            match self.read_metadata_list(first_metadata_addr) {
                Ok(meta) => meta,
                Err(e) if verifying => {
                    return Err(format!(
                        "Could not read metadata for item at logical offset {offset}: {e}"
                    ));
                }
                Err(e) => {
                    trace!("Skipping metadata for '{}' due to: {}", name, e);
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        // Store first_child_addr for lazy loading but don't recurse
        // We use zlib_metadata_addr to store our item reference, but we need
        // to communicate first_child_addr for later loading
        self.item_counter += 1;
        let item = Item {
            // The logical item address is stable across lazy and full traversal.
            id: offset,
            name,
            item_type,
            decompressed_size,
            // Store first_child_addr in zlib_metadata_addr for folders,
            // actual zlib_metadata_addr for files
            zlib_metadata_addr: if item_type == AD1_FOLDER_SIGNATURE {
                first_child_addr
            } else {
                zlib_metadata_addr
            },
            metadata,
            children: Vec::new(), // Empty - will be loaded on-demand
        };

        Ok((item, next_item_addr, first_child_addr))
    }

    /// Read a chain of items starting at the given offset
    /// Gracefully handles missing segments by stopping when data is unavailable
    pub fn read_item_chain(&mut self, offset: u64) -> Result<Vec<Item>, ContainerError> {
        let mut items = Vec::new();
        let mut next_addr = offset;
        while next_addr != 0 {
            match self.read_item(next_addr) {
                Ok((item, next)) => {
                    items.push(item);
                    next_addr = next;
                }
                Err(e) => {
                    // If we can't read an item (likely due to missing segment),
                    // return what we have so far
                    if items.is_empty() {
                        // If we couldn't read even the first item, propagate the error
                        return Err(ContainerError::from(e));
                    }
                    debug!(
                        "Stopping item chain read at offset 0x{:x}: {}",
                        next_addr, e
                    );
                    break;
                }
            }
        }
        Ok(items)
    }

    /// Read a single item at the given offset
    /// Returns error string on failure (for graceful handling in read_item_chain)
    fn read_item(&mut self, offset: u64) -> Result<(Item, u64), String> {
        // Read core item fields - these are mandatory
        let next_item_addr = self
            .read_u64(offset)
            .map_err(|e| format!("Failed to read next_item_addr at 0x{:x}: {}", offset, e))?;
        let first_child_offset = checked_ad1_offset(offset, ITEM_FIRST_CHILD_OFFSET)
            .ok_or_else(|| format!("first_child_addr offset overflow at 0x{:x}", offset))?;
        let first_child_addr = self.read_u64(first_child_offset).map_err(|e| {
            format!(
                "Failed to read first_child_addr at 0x{:x}: {}",
                first_child_offset, e
            )
        })?;
        let first_metadata_offset = checked_ad1_offset(offset, ITEM_FIRST_METADATA_OFFSET)
            .ok_or_else(|| format!("first_metadata_addr offset overflow at 0x{:x}", offset))?;
        let first_metadata_addr = self.read_u64(first_metadata_offset).map_err(|e| {
            format!(
                "Failed to read first_metadata_addr at 0x{:x}: {}",
                first_metadata_offset, e
            )
        })?;
        let zlib_metadata_offset = checked_ad1_offset(offset, ITEM_ZLIB_METADATA_OFFSET)
            .ok_or_else(|| format!("zlib_metadata_addr offset overflow at 0x{:x}", offset))?;
        let zlib_metadata_addr = self.read_u64(zlib_metadata_offset).map_err(|e| {
            format!(
                "Failed to read zlib_metadata_addr at 0x{:x}: {}",
                zlib_metadata_offset, e
            )
        })?;
        let decompressed_size_offset = checked_ad1_offset(offset, ITEM_DECOMPRESSED_SIZE_OFFSET)
            .ok_or_else(|| format!("decompressed_size offset overflow at 0x{:x}", offset))?;
        let decompressed_size = self.read_u64(decompressed_size_offset).map_err(|e| {
            format!(
                "Failed to read decompressed_size at 0x{:x}: {}",
                decompressed_size_offset, e
            )
        })?;
        let item_type_offset = checked_ad1_offset(offset, ITEM_TYPE_OFFSET)
            .ok_or_else(|| format!("item_type offset overflow at 0x{:x}", offset))?;
        let item_type = self.read_u32(item_type_offset).map_err(|e| {
            format!(
                "Failed to read item_type at 0x{:x}: {}",
                item_type_offset, e
            )
        })?;
        let name_length_offset = checked_ad1_offset(offset, ITEM_NAME_LENGTH_OFFSET)
            .ok_or_else(|| format!("name_length offset overflow at 0x{:x}", offset))?;
        let name_length_raw = self.read_u32(name_length_offset).map_err(|e| {
            format!(
                "Failed to read name_length at 0x{:x}: {}",
                name_length_offset, e
            )
        })?;
        let name_length = checked_ad1_length(name_length_raw)
            .ok_or_else(|| format!("name_length too large: {}", name_length_raw))?;
        let name_offset = checked_ad1_offset(offset, ITEM_NAME_OFFSET)
            .ok_or_else(|| format!("name offset overflow at 0x{:x}", offset))?;
        let name_bytes = self
            .read_bytes(name_offset, name_length)
            .map_err(|e| format!("Failed to read name at 0x{:x}: {}", name_offset, e))?;
        let mut name = bytes_to_string(&name_bytes, false);
        name = name.replace('/', "_");

        // Try to read metadata - gracefully handle missing segments
        let metadata = if first_metadata_addr != 0 {
            match self.read_metadata_list(first_metadata_addr) {
                Ok(meta) => meta,
                Err(e) => {
                    trace!("Skipping metadata for '{}' due to: {}", name, e);
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        // Try to read children - gracefully handle missing segments
        let children = if first_child_addr != 0 {
            match self.read_item_chain(first_child_addr) {
                Ok(kids) => kids,
                Err(e) => {
                    trace!("Skipping children for '{}' due to: {}", name, e);
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        self.item_counter += 1;
        let item = Item {
            id: offset,
            name,
            item_type,
            decompressed_size,
            zlib_metadata_addr,
            metadata,
            children,
        };

        Ok((item, next_item_addr))
    }

    /// Read metadata list starting at the given offset
    fn read_metadata_list(&mut self, offset: u64) -> Result<Vec<Metadata>, ContainerError> {
        let mut list = Vec::new();
        let mut next_addr = offset;
        let mut seen = HashSet::new();
        let mut remaining = 64 * 1024 * 1024;
        while next_addr != 0 {
            if !seen.insert(next_addr) || seen.len() > 65_536 {
                return Err(ContainerError::ParseError(format!(
                    "Repeated or excessive metadata records at logical offset {next_addr}"
                )));
            }
            let meta = self.read_metadata(next_addr, remaining)?;
            remaining -= meta.data.len();
            next_addr = meta.next_metadata_addr;
            list.push(meta);
        }
        Ok(list)
    }

    /// Read a single metadata entry
    fn read_metadata(&mut self, offset: u64, remaining: usize) -> Result<Metadata, ContainerError> {
        let next_metadata_addr = self.read_u64(offset)?;
        let category_offset =
            checked_ad1_offset(offset, METADATA_CATEGORY_OFFSET).ok_or_else(|| {
                ContainerError::ParseError("AD1 metadata category offset overflow".to_string())
            })?;
        let key_offset = checked_ad1_offset(offset, METADATA_KEY_OFFSET).ok_or_else(|| {
            ContainerError::ParseError("AD1 metadata key offset overflow".to_string())
        })?;
        let data_length_offset = checked_ad1_offset(offset, METADATA_DATA_LENGTH_OFFSET)
            .ok_or_else(|| {
                ContainerError::ParseError("AD1 metadata length offset overflow".to_string())
            })?;
        let data_offset = checked_ad1_offset(offset, METADATA_DATA_OFFSET).ok_or_else(|| {
            ContainerError::ParseError("AD1 metadata data offset overflow".to_string())
        })?;
        let category = self.read_u32(category_offset)?;
        let key = self.read_u32(key_offset)?;
        let data_length_raw = self.read_u32(data_length_offset)?;
        let data_length = checked_ad1_length(data_length_raw).ok_or_else(|| {
            ContainerError::ParseError(
                "AD1 metadata length is larger than memory limits".to_string(),
            )
        })?;
        if data_length > remaining {
            return Err(ContainerError::ParseError(format!(
                "AD1 item metadata exceeds 64 MiB at logical offset {offset}"
            )));
        }
        let data = self.read_bytes(data_offset, data_length)?;

        Ok(Metadata {
            next_metadata_addr,
            category,
            key,
            data,
        })
    }

    /// Read u32 at offset
    pub fn read_u32(&mut self, offset: u64) -> Result<u32, ContainerError> {
        let bytes = self.read_bytes(offset, 4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// Read u64 at offset
    pub fn read_u64(&mut self, offset: u64) -> Result<u64, ContainerError> {
        let bytes = self.read_bytes(offset, 8)?;
        Ok(u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    /// Read bytes at offset
    pub fn read_bytes(&mut self, offset: u64, length: usize) -> Result<Vec<u8>, ContainerError> {
        if length == 0 {
            return Ok(Vec::new());
        }
        let mut buf = vec![0u8; length];
        self.read_into(offset, &mut buf)?;
        Ok(buf)
    }

    /// Read into buffer at offset (handles multi-segment reads)
    fn read_into(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), ContainerError> {
        if buf.is_empty() {
            return Ok(());
        }

        let seg_span = segment_span(self.segment_header.fragments_size);
        if seg_span == 0 {
            return Err(ContainerError::ParseError(
                "Invalid AD1 fragment size: fragments_size is 0, cannot calculate segment span"
                    .to_string(),
            ));
        }
        let mut remaining = buf.len() as u64;
        let mut buf_cursor = 0usize;
        let mut file_cursor = (offset / seg_span) as usize;
        let mut data_cursor = offset - (seg_span * file_cursor as u64);

        // Pre-compute counts for error messages to avoid borrow conflicts
        let segment_count = self.file_sizes.len();
        let file_handle_count = self.files.len();

        while remaining > 0 {
            let file_size = self
                .file_sizes
                .get(file_cursor)
                .copied()
                .ok_or_else(|| ContainerError::SegmentError(format!(
                    "AD1 offset 0x{:x} out of range: requires segment {} but only {} segments available",
                    offset, file_cursor + 1, segment_count
                )))?;

            let file_opt = self.files.get_mut(file_cursor).ok_or_else(|| {
                ContainerError::SegmentError(format!(
                    "AD1 segment index {} out of range: only {} segment handles open",
                    file_cursor, file_handle_count
                ))
            })?;

            // Handle missing segment - return error with helpful message
            let file = file_opt.as_mut().ok_or_else(|| {
                ContainerError::SegmentError(format!(
                    "AD1 segment {} is missing - data at offset 0x{:x} is unavailable",
                    file_cursor + 1,
                    offset
                ))
            })?;

            // A short segment is a gap, not permission to substitute bytes from the next one.
            let to_read = remaining.min(seg_span - data_cursor);
            if to_read > file_size.saturating_sub(data_cursor) {
                return Err(ContainerError::SegmentError(format!(
                    "AD1 segment {} is truncated at data offset {file_size}",
                    file_cursor + 1
                )));
            }
            file.seek(SeekFrom::Start(data_cursor + AD1_LOGICAL_MARGIN))
                .map_err(|e| {
                    ContainerError::IoError(format!(
                        "Failed to seek to offset 0x{:x} in segment {}: {}",
                        data_cursor + AD1_LOGICAL_MARGIN,
                        file_cursor + 1,
                        e
                    ))
                })?;
            file.read_exact(&mut buf[buf_cursor..buf_cursor + to_read as usize])
                .map_err(|e| {
                    ContainerError::IoError(format!(
                        "Failed to read {} bytes at offset 0x{:x} in segment {}: {}",
                        to_read,
                        data_cursor + AD1_LOGICAL_MARGIN,
                        file_cursor + 1,
                        e
                    ))
                })?;

            buf_cursor += to_read as usize;
            remaining -= to_read;
            data_cursor = 0;
            file_cursor += 1;
        }

        Ok(())
    }

    /// Read and decompress file data for an item
    pub fn read_file_data(&mut self, item: &Item) -> Result<Arc<Vec<u8>>, ContainerError> {
        if item.decompressed_size == 0 {
            return Ok(Arc::new(Vec::new()));
        }
        if let Some(data) = self.search_cache(item.id) {
            return Ok(data);
        }
        if item.zlib_metadata_addr == 0 {
            return Err(ContainerError::ParseError(format!(
                "Item '{}' (id={}) has invalid zlib metadata address: 0x0",
                item.name, item.id
            )));
        }

        let addresses = self.read_zlib_chunk_addresses(item)?;
        let chunk_count = addresses.len().saturating_sub(1);

        let decompressed_size = usize::try_from(item.decompressed_size).map_err(|_| {
            ContainerError::ParseError(format!(
                "Item '{}' (id={}) has decompressed size larger than memory limits",
                item.name, item.id
            ))
        })?;

        // For small files (< 4 chunks), use sequential decompression
        // For larger files, use parallel decompression
        let data = if chunk_count < 4 {
            self.decompress_sequential(&addresses, decompressed_size)?
        } else {
            self.decompress_parallel(&addresses, decompressed_size)?
        };

        let data = Arc::new(data);
        self.cache_data(item.id, data.clone());
        Ok(data)
    }

    /// Read and decompress a bounded range of file data for an item.
    pub fn read_file_data_range(
        &mut self,
        item: &Item,
        offset: u64,
        size: usize,
    ) -> Result<Vec<u8>, ContainerError> {
        if offset > item.decompressed_size {
            return Err(ContainerError::ParseError(format!(
                "AD1 read offset {offset} beyond item '{}' decompressed size {}",
                item.name, item.decompressed_size
            )));
        }

        if offset == item.decompressed_size || size == 0 {
            return Ok(Vec::new());
        }

        if let Some(data) = self.search_cache(item.id) {
            let Some((start, end)) = Self::bounded_output_range(offset, size, data.len() as u64)?
            else {
                return Ok(Vec::new());
            };
            return Ok(data[start..end].to_vec());
        }

        if item.zlib_metadata_addr == 0 {
            return Err(ContainerError::ParseError(format!(
                "Item '{}' (id={}) has invalid zlib metadata address: 0x0",
                item.name, item.id
            )));
        }

        let Some((range_start, range_end)) =
            Self::bounded_output_range_u64(offset, size, item.decompressed_size)?
        else {
            return Ok(Vec::new());
        };
        let mut output = Vec::new();
        self.walk_range(item, range_start, range_end, |chunk, start, end| {
            Self::append_overlapping_chunk_range(
                &mut output,
                chunk,
                start,
                end,
                range_start,
                range_end,
            )
        })
        .map_err(|failure| failure.error)?;
        Ok(output)
    }

    fn read_zlib_chunk_addresses(&mut self, item: &Item) -> Result<Vec<u64>, ContainerError> {
        let chunk_count = self.read_u64(item.zlib_metadata_addr)?;
        if chunk_count > item.decompressed_size || chunk_count > 16_777_216 {
            return Err(ContainerError::ParseError("Invalid AD1 chunk count".into()));
        }
        let address_count = chunk_count.checked_add(1).ok_or_else(|| {
            ContainerError::ParseError(format!(
                "Item '{}' (id={}) has invalid zlib chunk count: {}",
                item.name, item.id, chunk_count
            ))
        })?;
        let mut addresses = Vec::with_capacity(usize::try_from(address_count).map_err(|_| {
            ContainerError::ParseError(format!(
                "Item '{}' (id={}) has zlib chunk table larger than memory limits",
                item.name, item.id
            ))
        })?);
        for index in 0..=chunk_count {
            let table_addr =
                Self::checked_zlib_chunk_table_entry_addr(item.zlib_metadata_addr, index)
                    .ok_or_else(|| {
                        ContainerError::ParseError(format!(
                            "Item '{}' (id={}) has overflowed zlib chunk table address",
                            item.name, item.id
                        ))
                    })?;
            let addr = self.read_u64(table_addr)?;
            addresses.push(addr);
        }
        Ok(addresses)
    }

    /// Sequential decompression for small files
    fn decompress_sequential(
        &mut self,
        addresses: &[u64],
        decompressed_size: usize,
    ) -> Result<Vec<u8>, ContainerError> {
        let chunk_count = addresses.len() - 1;
        let mut output = vec![0u8; decompressed_size];
        let mut data_index = 0usize;

        for index in 0..chunk_count {
            let start = addresses[index];
            let end = addresses[index + 1];
            let compressed_len = Self::checked_compressed_len(start, end)?;
            if compressed_len == 0 {
                continue;
            }
            let compressed = self.read_bytes(start, compressed_len)?;
            let remaining_output = output.len().checked_sub(data_index).ok_or_else(|| {
                ContainerError::ParseError(
                    "AD1 decompressed output cursor exceeded declared size".to_string(),
                )
            })?;
            let chunk = Self::read_zlib_chunk_limited(&compressed, remaining_output)?;
            let end_index = Self::checked_output_end_index(data_index, chunk.len(), output.len())?;
            output[data_index..end_index].copy_from_slice(&chunk[..end_index - data_index]);
            data_index = end_index;
        }

        Self::ensure_decompressed_size_complete(data_index, output.len())?;
        Ok(output)
    }

    /// Parallel decompression for large files
    fn decompress_parallel(
        &mut self,
        addresses: &[u64],
        decompressed_size: usize,
    ) -> Result<Vec<u8>, ContainerError> {
        let chunk_count = addresses.len() - 1;

        // Pre-read all compressed chunks sequentially (I/O bound)
        let mut compressed_chunks: Vec<(usize, Vec<u8>)> = Vec::with_capacity(chunk_count);
        for index in 0..chunk_count {
            let start = addresses[index];
            let end = addresses[index + 1];
            let compressed_len = Self::checked_compressed_len(start, end)?;
            if compressed_len == 0 {
                continue;
            }
            let compressed = self.read_bytes(start, compressed_len)?;
            compressed_chunks.push((index, compressed));
        }

        // Decompress in parallel (CPU bound)
        let decompressed_chunks: Vec<Result<(usize, Vec<u8>), ContainerError>> = compressed_chunks
            .par_iter()
            .map(|(index, compressed)| {
                let chunk = Self::read_zlib_chunk_limited(compressed, decompressed_size)?;
                Ok((*index, chunk))
            })
            .collect();

        // Assemble output in order
        let mut output = vec![0u8; decompressed_size];
        let mut data_index = 0usize;

        // Sort by index to maintain order
        let mut sorted_chunks: Vec<(usize, Vec<u8>)> =
            Vec::with_capacity(decompressed_chunks.len());
        for result in decompressed_chunks {
            sorted_chunks.push(result?);
        }
        sorted_chunks.sort_by_key(|(idx, _)| *idx);

        for (_, chunk) in sorted_chunks {
            let end_index = Self::checked_output_end_index(data_index, chunk.len(), output.len())?;
            output[data_index..end_index].copy_from_slice(&chunk[..end_index - data_index]);
            data_index = end_index;
        }

        Self::ensure_decompressed_size_complete(data_index, output.len())?;
        Ok(output)
    }

    /// Read only the table slots needed by this range. Process a bounded
    /// window at a time so whole-file verification needs no large address list.
    /// A partial read validates its entire zlib block, including the trailer.
    fn walk_range(
        &mut self,
        item: &Item,
        range_start: u64,
        range_end: u64,
        mut visit: impl FnMut(&[u8], u64, u64) -> Result<(), ContainerError>,
    ) -> Result<(), RangeFailure> {
        const WINDOW: u64 = 1024;
        const MAX_BLOCK: usize = 64 * 1024 * 1024;
        let table = item.zlib_metadata_addr;
        let count = self.read_u64(table)?;
        let size = u64::from(self.logical_header.zlib_chunk_size);
        if count == 0
            || count > item.decompressed_size
            || count > 16_777_216
            || (size != 0 && count != item.decompressed_size.div_ceil(size))
        {
            return Err(ContainerError::ParseError(format!(
                "Invalid AD1 chunk count at logical offset {table}"
            ))
            .into());
        }
        // With no declared block size, only a sequential pass can locate
        // the range. Otherwise go directly to the first relevant block.
        let mut index = range_start.checked_div(size).unwrap_or(0);
        let limit = if size == 0 {
            count
        } else {
            range_end.div_ceil(size)
        };
        let mut pos = declared_ad1_chunk_start(index as usize, size)?;
        let mut decoder = flate2::Decompress::new(true);
        let mut compressed = Vec::new();
        let mut decoded = Vec::new();
        while index < limit && pos < range_end {
            let n = (limit - index).min(WINDOW);
            let at = Self::checked_zlib_chunk_table_entry_addr(table, index)
                .ok_or_else(|| ContainerError::ParseError("AD1 chunk table overflow".into()))?;
            let slots = self.read_bytes(at, (n as usize + 1) * 8)?;
            let mut addresses = slots
                .chunks_exact(8)
                .map(|v| u64::from_le_bytes(v.try_into().unwrap()));
            let mut offset = addresses.next().unwrap();
            for next in addresses {
                let problem = |reason: &str| RangeFailure {
                    error: ContainerError::IoError(format!(
                        "AD1 block at logical offset {offset} (file offset {pos}): {reason}"
                    )),
                    block: Some(BlockFailure {
                        logical_offset: offset,
                        file_offset: pos,
                        reason: reason.to_owned(),
                    }),
                };
                let len = Self::checked_compressed_len(offset, next)
                    .map_err(|err| problem(&err.to_string()))?;
                if len == 0 || len > MAX_BLOCK {
                    return Err(problem("invalid compressed length"));
                }
                compressed.resize(len, 0);
                self.read_into(offset, &mut compressed)
                    .map_err(|err| problem(&err.to_string()))?;
                let remaining = item.decompressed_size - pos;
                if size == 0 {
                    decoded = Self::read_zlib_chunk_limited(
                        &compressed,
                        remaining.min(MAX_BLOCK as u64) as usize,
                    )
                    .map_err(|err| problem(&err.to_string()))?;
                } else {
                    let expected = remaining.min(size) as usize;
                    if expected > MAX_BLOCK {
                        return Err(problem("declared AD1 block exceeds 64 MiB"));
                    }
                    decoded.resize(expected + 1, 0);
                    decoder.reset(true);
                    let status = decoder
                        .decompress(&compressed, &mut decoded, flate2::FlushDecompress::Finish)
                        .map_err(|err| problem(&err.to_string()))?;
                    if status != flate2::Status::StreamEnd
                        || decoder.total_in() != len as u64
                        || decoder.total_out() != expected as u64
                    {
                        return Err(problem("incomplete or oversized zlib block"));
                    }
                    decoded.truncate(expected);
                }
                let end = declared_ad1_chunk_end(pos, decoded.len() as u64)?;
                visit(&decoded, pos, end)?;
                pos = end;
                offset = next;
                if pos >= range_end {
                    return Ok(());
                }
            }
            index += n;
        }
        Err(ContainerError::IoError(format!(
            "AD1 decompressed range ended early at file offset {pos}, expected {range_end}"
        ))
        .into())
    }

    /// O(1) cache lookup using HashMap
    fn search_cache(&mut self, item_id: u64) -> Option<Arc<Vec<u8>>> {
        if let Some(entry) = self.cache.get_mut(&item_id) {
            entry.access_count = entry.access_count.saturating_add(1);
            return Some(entry.data.clone());
        }
        None
    }

    /// LRU cache insertion with eviction
    fn cache_data(&mut self, item_id: u64, data: Arc<Vec<u8>>) {
        if self.cache.contains_key(&item_id) {
            return;
        }

        // Evict oldest entry if cache is full - O(1) with VecDeque
        if self.cache.len() >= CACHE_SIZE {
            if let Some(oldest_id) = self.cache_order.pop_front() {
                self.cache.remove(&oldest_id);
            }
        }

        self.cache.insert(
            item_id,
            CacheEntry {
                data,
                access_count: 1,
            },
        );
        self.cache_order.push_back(item_id);
    }

    fn checked_zlib_chunk_table_entry_addr(base: u64, index: u64) -> Option<u64> {
        let slot = index.checked_add(1)?;
        let offset = slot.checked_mul(ZLIB_CHUNK_ADDR_SIZE)?;
        base.checked_add(offset)
    }

    fn checked_compressed_len(start: u64, end: u64) -> Result<usize, ContainerError> {
        let len = end.checked_sub(start).ok_or_else(|| {
            ContainerError::ParseError("AD1 zlib chunk addresses are out of order".to_string())
        })?;
        usize::try_from(len).map_err(|_| {
            ContainerError::ParseError(
                "AD1 zlib chunk length is larger than memory limits".to_string(),
            )
        })
    }

    fn read_zlib_chunk_limited(
        compressed: &[u8],
        max_output_len: usize,
    ) -> Result<Vec<u8>, ContainerError> {
        // Without a declared block size, decode incrementally. A complete
        // plaintext prefix can precede a missing or invalid zlib trailer.
        // Require the stream end to coincide with the next address slot.
        let mut decoder = flate2::Decompress::new(true);
        let mut chunk = Vec::new();
        let mut buffer = [0u8; 16 * 1024];
        loop {
            let start = decoder.total_in() as usize;
            let remaining = max_output_len - chunk.len();
            let limit = buffer.len().min(remaining.saturating_add(1));
            let status = decoder
                .decompress(
                    &compressed[start..],
                    &mut buffer[..limit],
                    flate2::FlushDecompress::None,
                )
                .map_err(|e| ContainerError::IoError(format!("Zlib inflate error: {e}")))?;
            let consumed = decoder.total_in() as usize;
            let written = decoder.total_out() as usize - chunk.len();
            if written > remaining {
                return Err(ContainerError::ParseError(
                    "AD1 zlib chunk inflated beyond declared output size".to_string(),
                ));
            }
            chunk.extend_from_slice(&buffer[..written]);
            if status == flate2::Status::StreamEnd {
                if consumed != compressed.len() {
                    return Err(ContainerError::IoError(
                        "Trailing bytes in AD1 zlib block".into(),
                    ));
                }
                return Ok(chunk);
            }
            if consumed == start && written == 0 {
                return Err(ContainerError::IoError("Incomplete AD1 zlib block".into()));
            }
        }
    }

    fn checked_output_end_index(
        data_index: usize,
        chunk_len: usize,
        output_len: usize,
    ) -> Result<usize, ContainerError> {
        let end_index = data_index.checked_add(chunk_len).ok_or_else(|| {
            ContainerError::ParseError("AD1 decompressed output offset overflow".to_string())
        })?;
        if end_index > output_len {
            return Err(ContainerError::ParseError(
                "AD1 zlib chunk inflated beyond declared output size".to_string(),
            ));
        }
        Ok(end_index)
    }

    fn ensure_decompressed_size_complete(
        actual_len: usize,
        expected_len: usize,
    ) -> Result<(), ContainerError> {
        if actual_len != expected_len {
            return Err(ContainerError::IoError(format!(
                "AD1 decompressed data ended early: expected {} bytes, got {} bytes",
                expected_len, actual_len
            )));
        }
        Ok(())
    }

    fn bounded_output_range(
        offset: u64,
        size: usize,
        len: u64,
    ) -> Result<Option<(usize, usize)>, ContainerError> {
        let Some((start, end)) = Self::bounded_output_range_u64(offset, size, len)? else {
            return Ok(None);
        };
        let start = usize::try_from(start).map_err(|_| {
            ContainerError::ParseError("AD1 range start is larger than memory limits".to_string())
        })?;
        let end = usize::try_from(end).map_err(|_| {
            ContainerError::ParseError("AD1 range end is larger than memory limits".to_string())
        })?;
        Ok(Some((start, end)))
    }

    fn bounded_output_range_u64(
        offset: u64,
        size: usize,
        len: u64,
    ) -> Result<Option<(u64, u64)>, ContainerError> {
        if offset > len {
            return Err(ContainerError::ParseError(format!(
                "AD1 read offset {offset} beyond output size {len}"
            )));
        }

        if offset == len || size == 0 {
            return Ok(None);
        }
        let end = offset.saturating_add(size as u64).min(len);
        Ok(Some((offset, end)))
    }

    fn append_overlapping_chunk_range(
        output: &mut Vec<u8>,
        chunk: &[u8],
        chunk_start: u64,
        chunk_end: u64,
        range_start: u64,
        range_end: u64,
    ) -> Result<(), ContainerError> {
        if chunk_end <= range_start || chunk_start >= range_end {
            return Ok(());
        }

        let copy_start = range_start.saturating_sub(chunk_start);
        let copy_end = range_end.min(chunk_end).saturating_sub(chunk_start);
        let copy_start = usize::try_from(copy_start).map_err(|_| {
            ContainerError::ParseError("AD1 chunk range start is too large".to_string())
        })?;
        let copy_end = usize::try_from(copy_end).map_err(|_| {
            ContainerError::ParseError("AD1 chunk range end is too large".to_string())
        })?;
        output.extend_from_slice(&chunk[copy_start..copy_end]);
        Ok(())
    }

    /// Verify item hash with progress callback
    pub fn verify_item_with_progress<F>(
        &mut self,
        item: &Item,
        parent_path: &str,
        params: &mut VerifyParams<'_, F>,
    ) -> Result<(), ContainerError>
    where
        F: FnMut(u64, u64),
    {
        let path = join_path(parent_path, &item.name);
        if item.item_type != AD1_FOLDER_SIGNATURE {
            let stored = match params.algorithm {
                HashAlgorithm::Md5 => find_hash(&item.metadata, MD5_HASH),
                HashAlgorithm::Sha1 => find_hash(&item.metadata, SHA1_HASH),
                HashAlgorithm::Sha256 => find_sha256_hash(&item.metadata),
                HashAlgorithm::Sha512
                | HashAlgorithm::Blake3
                | HashAlgorithm::Blake2
                | HashAlgorithm::Xxh3
                | HashAlgorithm::Xxh64
                | HashAlgorithm::Crc32 => None,
            };

            let data = self.read_file_data(item)?;
            let computed = compute_hash(&data, params.algorithm);

            let (status, stored_for_output) = match &stored {
                Some(stored_hash) => {
                    // Compare hashes case-insensitively (both should be lowercase, but be safe)
                    let matches = stored_hash.eq_ignore_ascii_case(&computed);
                    if matches {
                        (VerifyStatus::Ok, Some(stored_hash.clone()))
                    } else {
                        debug!(
                            path = %path,
                            stored = %stored_hash,
                            computed = %computed,
                            size = item.decompressed_size,
                            "Hash mismatch"
                        );
                        (VerifyStatus::Nok, Some(stored_hash.clone()))
                    }
                }
                None => {
                    trace!(path = %path, "No stored hash, computed only");
                    (VerifyStatus::Computed, None)
                }
            };

            params.out.push(VerifyEntry {
                path: path.clone(),
                status,
                algorithm: Some(params.algorithm.name().to_string()),
                computed: Some(computed),
                stored: stored_for_output,
                size: Some(item.decompressed_size),
            });

            *params.current += 1;
            (params.progress_callback)(*params.current, params.total);
        }

        for child in &item.children {
            self.verify_item_with_progress(child, &path, params)?;
        }

        Ok(())
    }

    /// Extract item with progress callback
    pub fn extract_item_with_progress<F>(
        &mut self,
        item: &Item,
        output_dir: &Path,
        current: &mut u64,
        total: u64,
        progress_callback: &mut F,
    ) -> Result<(), ContainerError>
    where
        F: FnMut(u64, u64),
    {
        let item_path = checked_ad1_item_output_path(output_dir, &item.name)?;
        if item.item_type == AD1_FOLDER_SIGNATURE {
            fs::create_dir_all(&item_path)
                .map_err(|e| format!("Failed to create directory {:?}: {e}", item_path))?;
        } else if item.item_type == 0 {
            if let Some(parent) = item_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create directory {:?}: {e}", parent))?;
            }
            let data = self.read_file_data(item)?;
            let mut file = File::create(&item_path)
                .map_err(|e| format!("Failed to create file {:?}: {e}", item_path))?;
            file.write_all(&data)
                .map_err(|e| format!("Failed to write file {:?}: {e}", item_path))?;

            *current += 1;
            progress_callback(*current, total);
        }

        for child in &item.children {
            self.extract_item_with_progress(child, &item_path, current, total, progress_callback)?;
        }

        apply_metadata(&item_path, &item.metadata)?;
        Ok(())
    }
}

fn declared_ad1_chunk_start(index: usize, chunk_size: u64) -> Result<u64, ContainerError> {
    let index = u64::try_from(index).map_err(|_| {
        ContainerError::ParseError("AD1 chunk index is larger than memory limits".to_string())
    })?;
    index
        .checked_mul(chunk_size)
        .ok_or_else(|| ContainerError::ParseError("AD1 declared chunk offset overflow".to_string()))
}

fn declared_ad1_chunk_end(chunk_start: u64, chunk_size: u64) -> Result<u64, ContainerError> {
    chunk_start
        .checked_add(chunk_size)
        .ok_or_else(|| ContainerError::ParseError("AD1 declared chunk end overflow".to_string()))
}

fn checked_ad1_offset(offset: u64, field_offset: u64) -> Option<u64> {
    offset.checked_add(field_offset)
}

fn checked_ad1_length(length: u32) -> Option<usize> {
    usize::try_from(length).ok()
}

pub(crate) fn is_safe_ad1_item_name(name: &str) -> bool {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('\0')
        || name.contains('/')
        || name.contains('\\')
    {
        return false;
    }

    let bytes = name.as_bytes();
    !(bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic())
}

fn checked_ad1_item_output_path(
    output_dir: &Path,
    item_name: &str,
) -> Result<PathBuf, ContainerError> {
    if !is_safe_ad1_item_name(item_name) {
        return Err(ContainerError::ParseError(format!(
            "AD1 item name is unsafe for extraction: {item_name:?}"
        )));
    }

    Ok(output_dir.join(item_name))
}

/// First failed block per unreadable file. A block can span segments. Physical
/// coordinates identify its start, which may precede the damaged bytes.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedFailure {
    pub path: String,
    pub item_addr: u64,
    pub data_addr: u64,
    pub size: u64,
    pub logical_offset: Option<u64>,
    pub file_offset: Option<u64>,
    /// One-based segment number, as in .ad1, .ad2, ...
    pub segment: Option<u32>,
    /// Byte offset relative to the beginning of the physical segment file.
    pub physical_offset: Option<u64>,
    pub reason: String,
}

/// Verify the embedded MD5 and SHA-1 values in one pass. Counts refer to
/// files, including those for which only one of the digests was stored.
#[derive(Default, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedCheck {
    pub matched: u64,
    pub mismatched: u64,
    pub no_digest: u64,
    pub unreadable: u64,
    pub read_errors: Vec<String>,
    pub failures: Vec<EmbeddedFailure>,
    pub md5_checked: u64,
    pub sha1_checked: u64,
    pub examples: Vec<String>,
}

pub fn verify_embedded(path: &str) -> Result<EmbeddedCheck, String> {
    let status = crate::get_container_status_v2(path).map_err(|e| e.to_string())?;
    if !status.is_complete {
        return Err(status.status_message);
    }
    let mut session = Session::open_lazy(path).map_err(|e| e.to_string())?;
    session.check_embedded_tree()
}

impl Session {
    /// A directory preview may stop at a missing sibling or skip malformed
    /// metadata. An integrity check must never report that prefix as complete.
    fn check_embedded_tree(&mut self) -> Result<EmbeddedCheck, String> {
        if !self.missing_segments.is_empty() {
            return Err(format!("Missing AD1 segments {:?}", self.missing_segments));
        }
        let mut result = EmbeddedCheck::default();
        let mut pending = vec![(self.first_item_addr(), 0)];
        let mut parent = String::new();
        let mut seen = HashSet::new();
        while let Some((addr, parent_len)) = pending.pop() {
            if addr == 0 {
                continue;
            }
            if !seen.insert(addr) || seen.len() > 4_194_304 {
                return Err(format!(
                    "Repeated or excessive AD1 items at logical offset {addr}"
                ));
            }
            parent.truncate(parent_len);
            let (item, next, first_child) = self.read_item_shallow(addr, true)?;
            if parent.len() + item.name.len() + 1 > 32 * 1024 {
                return Err(format!("AD1 path exceeds 32 KiB at logical offset {addr}"));
            }
            self.check_embedded_item(&item, &parent, &mut result)?;
            if next != 0 {
                pending.push((next, parent_len));
            }
            if first_child != 0 {
                parent = join_path(&parent, &item.name);
                pending.push((first_child, parent.len()));
            }
        }
        Ok(result)
    }

    fn physical_block_start(&self, logical: u64) -> Option<(u32, u64)> {
        let span = segment_span(self.segment_header.fragments_size);
        let index = usize::try_from(logical.checked_div(span)?).ok()?;
        let relative = logical % span;
        // A corrupt address slot may point outside the available image.
        if relative >= *self.file_sizes.get(index)? {
            return None;
        }
        let number = u32::try_from(index).ok()?.checked_add(1)?;
        Some((number, relative + AD1_LOGICAL_MARGIN))
    }

    fn check_embedded_item(
        &mut self,
        item: &Item,
        parent: &str,
        result: &mut EmbeddedCheck,
    ) -> Result<(), String> {
        let path = join_path(parent, &item.name);
        if item.item_type != AD1_FOLDER_SIGNATURE {
            let md5 = find_hash(&item.metadata, MD5_HASH);
            let sha1 = find_hash(&item.metadata, SHA1_HASH);
            if md5.is_none() && sha1.is_none() {
                result.no_digest += 1;
            } else if let Ok((m, s)) = self.embedded_digests(item).inspect_err(|failure| {
                // Entries have independent offsets. A broken payload does not
                // invalidate checks on other files in a readable directory.
                result.unreadable += 1;
                if result.read_errors.len() < 512 {
                    result
                        .read_errors
                        .push(format!("{path} — {}", failure.error));
                    let block = failure.block.as_ref();
                    let logical_offset = block.map(|b| b.logical_offset);
                    let file_offset = block.map(|b| b.file_offset);
                    let (segment, physical_offset) = logical_offset
                        .and_then(|offset| self.physical_block_start(offset))
                        .unzip();
                    result.failures.push(EmbeddedFailure {
                        path: path.clone(),
                        item_addr: item.id,
                        data_addr: item.zlib_metadata_addr,
                        size: item.decompressed_size,
                        logical_offset,
                        file_offset,
                        segment,
                        physical_offset,
                        reason: block
                            .map_or_else(|| failure.error.to_string(), |b| b.reason.clone()),
                    });
                }
            }) {
                result.md5_checked += u64::from(md5.is_some());
                result.sha1_checked += u64::from(sha1.is_some());
                if md5.is_some_and(|h| !m.eq_ignore_ascii_case(&h))
                    || sha1.is_some_and(|h| !s.eq_ignore_ascii_case(&h))
                {
                    result.mismatched += 1;
                    if result.examples.len() < 5 {
                        result.examples.push(path.clone());
                    }
                } else {
                    result.matched += 1;
                }
            }
        }
        Ok(())
    }

    fn embedded_digests(&mut self, item: &Item) -> Result<(String, String), RangeFailure> {
        use ffx_common::hash::StreamingHasher;
        let mut md5 = StreamingHasher::new(HashAlgorithm::Md5);
        let mut sha1 = StreamingHasher::new(HashAlgorithm::Sha1);
        if item.decompressed_size > 0 {
            if item.zlib_metadata_addr == 0 {
                return Err(
                    ContainerError::ParseError("Missing compressed data address".into()).into(),
                );
            }
            self.walk_range(item, 0, item.decompressed_size, |chunk, _, _| {
                md5.update(chunk);
                sha1.update(chunk);
                Ok(())
            })?;
        }
        Ok((md5.finalize(), sha1.finalize()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::ZlibEncoder, Compression};
    use std::collections::{HashMap, VecDeque};
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn unreadable_file_does_not_hide_later_embedded_matches() {
        let dir = TempDir::new().unwrap();
        let file = create_minimal_ad1(dir.path(), "partial.ad1");
        let mut session = test_session_for_logical_data(&file, 0);
        let mut result = EmbeddedCheck::default();
        let mut item = Item {
            id: 1,
            name: "broken".into(),
            item_type: 0,
            decompressed_size: 1,
            zlib_metadata_addr: 0,
            metadata: vec![Metadata {
                next_metadata_addr: 0,
                category: crate::types::HASH_INFO,
                key: MD5_HASH,
                data: b"d41d8cd98f00b204e9800998ecf8427e".to_vec(),
            }],
            children: vec![],
        };
        session.check_embedded_item(&item, "", &mut result).unwrap();
        item.name = "empty".into();
        item.decompressed_size = 0;
        session.check_embedded_item(&item, "", &mut result).unwrap();
        assert_eq!(result.unreadable, 1);
        assert!(result.read_errors[0].contains("broken"));
        let failure = &result.failures[0];
        assert_eq!(failure.path, "broken");
        assert_eq!(failure.logical_offset, None);
        assert_eq!(failure.file_offset, None);
        assert_eq!(failure.segment, None);
        assert_eq!(failure.physical_offset, None);
        assert_eq!(result.matched, 1);
        assert_eq!(result.md5_checked, 1);
        assert_eq!(result.mismatched, 0);
    }

    /// Create a minimal (but incomplete) AD1 file for testing error paths
    #[allow(dead_code)]
    fn create_minimal_ad1(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        let mut file = File::create(&path).unwrap();

        // Write AD1 segment header signature: "ADSEGMENTEDFILE\0"
        file.write_all(b"ADSEGMENTEDFILE\0").unwrap();
        // Fill header with some data (segment header is 512 bytes)
        file.write_all(&[0u8; 496]).unwrap();

        path
    }

    fn zlib_bytes(data: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    fn write_u64_le(buf: &mut [u8], offset: usize, value: u64) {
        buf[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }

    fn test_session_for_logical_data(path: &std::path::Path, logical_len: u64) -> Session {
        Session {
            segment_header: SegmentHeader {
                signature: [0; 16],
                segment_index: 1,
                segment_number: 1,
                fragments_size: 1,
                header_size: AD1_LOGICAL_MARGIN as u32,
            },
            logical_header: LogicalHeader {
                signature: [0; 16],
                image_version: 4,
                zlib_chunk_size: 4,
                logical_metadata_addr: 0,
                first_item_addr: 0,
                data_source_name_length: 0,
                ad_signature: [0; 4],
                data_source_name_addr: 0,
                attrguid_footer_addr: 0,
                locsguid_footer_addr: 0,
                data_source_name: String::new(),
            },
            files: vec![Some(File::open(path).unwrap())],
            file_sizes: vec![logical_len],
            item_counter: 0,
            root_items: Vec::new(),
            cache: HashMap::with_capacity(CACHE_SIZE),
            cache_order: VecDeque::with_capacity(CACHE_SIZE),
            missing_segments: Vec::new(),
        }
    }

    #[test]
    fn test_session_open_nonexistent() {
        let result = Session::open("/nonexistent/path/file.ad1");
        assert!(result.is_err());
    }

    #[test]
    fn test_session_open_empty_file() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("empty.ad1");
        File::create(&path).unwrap();

        let result = Session::open(path.to_str().unwrap());
        assert!(result.is_err());
    }

    #[test]
    fn test_session_open_invalid_signature() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("invalid.ad1");
        let mut file = File::create(&path).unwrap();
        file.write_all(b"NOT A VALID AD1 SIGNATURE____").unwrap();
        file.write_all(&[0u8; 1000]).unwrap(); // Pad it

        let result = Session::open(path.to_str().unwrap());
        assert!(result.is_err());
        // The error should mention signature or validation
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("AD1")
                || err.contains("signature")
                || err.contains("Invalid")
                || err.contains("format")
        );
    }

    #[test]
    fn test_cache_entry_clone() {
        let entry = CacheEntry {
            data: Arc::new(vec![1, 2, 3]),
            access_count: 5,
        };
        let cloned = entry.clone();

        assert_eq!(*cloned.data, vec![1, 2, 3]);
        assert_eq!(cloned.access_count, 5);
        // Should share the same Arc
        assert!(Arc::ptr_eq(&entry.data, &cloned.data));
    }

    #[test]
    fn test_verify_params_structure() {
        let mut results: Vec<VerifyEntry> = vec![];
        let mut current: u64 = 0;

        {
            let params = VerifyParams {
                algorithm: HashAlgorithm::Md5,
                out: &mut results,
                current: &mut current,
                total: 10,
                progress_callback: &mut |_curr: usize, _tot: usize| {},
            };
            // Just test that params can be created
            assert_eq!(params.total, 10);
        }
    }

    #[test]
    fn test_verify_status_ok() {
        let status = VerifyStatus::Ok;
        assert!(status.is_ok());
        assert!(!status.is_error());
        assert_eq!(status.to_string(), "ok");
    }

    #[test]
    fn test_verify_status_nok() {
        let status = VerifyStatus::Nok;
        assert!(!status.is_ok());
        assert!(status.is_error());
        assert_eq!(status.to_string(), "nok");
    }

    #[test]
    fn test_verify_status_computed() {
        let status = VerifyStatus::Computed;
        assert!(status.is_ok()); // computed is still ok (no mismatch)
        assert!(!status.is_error());
        assert_eq!(status.to_string(), "computed");
    }

    #[test]
    fn test_verify_status_equality() {
        assert_eq!(VerifyStatus::Ok, VerifyStatus::Ok);
        assert_ne!(VerifyStatus::Ok, VerifyStatus::Nok);
        assert_ne!(VerifyStatus::Nok, VerifyStatus::Computed);
    }

    #[test]
    fn test_checked_ad1_offset_overflow() {
        assert_eq!(checked_ad1_offset(u64::MAX, 1), None);
    }

    #[test]
    fn test_checked_ad1_length_conversion() {
        assert_eq!(checked_ad1_length(16), Some(16));
    }

    #[test]
    fn test_safe_ad1_item_name_accepts_leaf_names() {
        assert!(is_safe_ad1_item_name("report.pdf"));
        assert!(is_safe_ad1_item_name("readme..txt"));
        assert!(is_safe_ad1_item_name("case notes.txt"));
    }

    #[test]
    fn test_safe_ad1_item_name_rejects_traversal_and_separators() {
        assert!(!is_safe_ad1_item_name(""));
        assert!(!is_safe_ad1_item_name("."));
        assert!(!is_safe_ad1_item_name(".."));
        assert!(!is_safe_ad1_item_name("../evil.txt"));
        assert!(!is_safe_ad1_item_name("nested/file.txt"));
        assert!(!is_safe_ad1_item_name(r"nested\file.txt"));
        assert!(!is_safe_ad1_item_name("bad\0name"));
        assert!(!is_safe_ad1_item_name("C:evil.txt"));
    }

    #[test]
    fn test_checked_ad1_item_output_path_rejects_unsafe_name() {
        let temp_dir = TempDir::new().unwrap();

        let err = checked_ad1_item_output_path(temp_dir.path(), "../evil.txt").unwrap_err();

        assert!(err
            .to_string()
            .contains("AD1 item name is unsafe for extraction"));
    }

    #[test]
    fn test_checked_zlib_chunk_table_entry_addr_overflow() {
        assert_eq!(
            Session::checked_zlib_chunk_table_entry_addr(u64::MAX, 0),
            None
        );
        assert_eq!(
            Session::checked_zlib_chunk_table_entry_addr(8, u64::MAX),
            None
        );
    }

    #[test]
    fn test_checked_compressed_len_rejects_reversed_addresses() {
        assert!(Session::checked_compressed_len(10, 5).is_err());
    }

    #[test]
    fn test_checked_output_end_index_accepts_exact_end() {
        assert_eq!(Session::checked_output_end_index(6, 2, 8).unwrap(), 8);
    }

    #[test]
    fn test_checked_output_end_index_rejects_overflow() {
        assert!(Session::checked_output_end_index(6, 3, 8).is_err());
        assert!(Session::checked_output_end_index(6, usize::MAX, 8).is_err());
    }

    #[test]
    fn test_read_zlib_chunk_limited_rejects_over_declared_output() {
        let compressed = zlib_bytes(b"abcdef");

        let err = Session::read_zlib_chunk_limited(&compressed, 5).unwrap_err();

        assert!(err
            .to_string()
            .contains("inflated beyond declared output size"));
    }

    #[test]
    fn test_read_zlib_chunk_limited_accepts_exact_declared_output() {
        let compressed = zlib_bytes(b"abcdef");

        let chunk = Session::read_zlib_chunk_limited(&compressed, 6).unwrap();

        assert_eq!(chunk, b"abcdef");
    }

    #[test]
    fn zlib_fallback_checks_the_trailer_across_buffer_boundaries() {
        let plain = vec![7u8; 65536];
        let compressed = zlib_bytes(&plain);
        assert_eq!(
            Session::read_zlib_chunk_limited(&compressed, plain.len()).unwrap(),
            plain
        );
        let mut extra = compressed.clone();
        extra.push(0);
        for bad in [compressed[..compressed.len() - 1].to_vec(), extra] {
            let tmp = TempDir::new().unwrap();
            let (mut session, item) = range_fixture(tmp.path(), &[bad], plain.len() as u64);
            session.logical_header.zlib_chunk_size = 0;
            assert!(session.read_file_data(&item).is_err());
            assert!(session.read_file_data_range(&item, 0, 1).is_err());
            assert!(session.embedded_digests(&item).is_err());
        }
    }

    #[test]
    fn test_ensure_decompressed_size_complete_rejects_short_output() {
        let err = Session::ensure_decompressed_size_complete(4, 6).unwrap_err();

        assert!(err.to_string().contains("ended early"));
    }

    #[test]
    fn test_bounded_output_range_saturates_to_end() {
        assert_eq!(
            Session::bounded_output_range(4, usize::MAX, 6).unwrap(),
            Some((4, 6))
        );
        assert_eq!(Session::bounded_output_range(6, 4, 6).unwrap(), None);
    }

    #[test]
    fn test_bounded_output_range_rejects_offset_past_eof() {
        let err = Session::bounded_output_range(7, 4, 6).unwrap_err();

        assert!(err
            .to_string()
            .contains("AD1 read offset 7 beyond output size 6"));
    }

    #[test]
    fn test_append_overlapping_chunk_range_copies_only_overlap() {
        let mut output = Vec::new();

        Session::append_overlapping_chunk_range(&mut output, b"abcdef", 10, 16, 12, 15).unwrap();

        assert_eq!(output, b"cde");
    }

    #[test]
    fn test_append_overlapping_chunk_range_skips_non_overlap() {
        let mut output = Vec::new();

        Session::append_overlapping_chunk_range(&mut output, b"abcdef", 0, 6, 10, 12).unwrap();

        assert!(output.is_empty());
    }

    #[test]
    fn test_read_file_data_range_skips_declared_chunks_before_range() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("range.ad1");
        let table_addr = 32usize;
        let first_addr = 128usize;
        let invalid_chunk = b"bad!";
        let valid_chunk = zlib_bytes(b"cccc");
        let second_addr = first_addr + invalid_chunk.len();
        let third_addr = second_addr + invalid_chunk.len();
        let end_addr = third_addr + valid_chunk.len();
        let mut logical = vec![0u8; end_addr];

        write_u64_le(&mut logical, table_addr, 3);
        write_u64_le(&mut logical, table_addr + 8, first_addr as u64);
        write_u64_le(&mut logical, table_addr + 16, second_addr as u64);
        write_u64_le(&mut logical, table_addr + 24, third_addr as u64);
        write_u64_le(&mut logical, table_addr + 32, end_addr as u64);
        logical[first_addr..second_addr].copy_from_slice(invalid_chunk);
        logical[second_addr..third_addr].copy_from_slice(invalid_chunk);
        logical[third_addr..end_addr].copy_from_slice(&valid_chunk);

        let mut physical = vec![0u8; AD1_LOGICAL_MARGIN as usize];
        physical.extend_from_slice(&logical);
        std::fs::write(&path, physical).unwrap();

        let mut session = test_session_for_logical_data(&path, logical.len() as u64);
        let item = Item {
            id: 1,
            name: "late-range.bin".to_string(),
            item_type: 0,
            decompressed_size: 12,
            zlib_metadata_addr: table_addr as u64,
            metadata: Vec::new(),
            children: Vec::new(),
        };

        let data = session.read_file_data_range(&item, 8, 4).unwrap();

        assert_eq!(data, b"cccc");
        // A successful preview does not cover earlier compressed blocks.
        assert!(session.embedded_digests(&item).is_err());
    }

    fn range_fixture(dir: &Path, blocks: &[Vec<u8>], len: u64) -> (Session, Item) {
        let path = dir.join("ranges.ad1");
        let mut logical = vec![0u8; (48 + blocks.len() * 8).max(128)];
        write_u64_le(&mut logical, 32, blocks.len() as u64);
        for (i, bytes) in blocks.iter().enumerate() {
            let offset = logical.len() as u64;
            write_u64_le(&mut logical, 40 + i * 8, offset);
            logical.extend(bytes);
        }
        let end = logical.len() as u64;
        write_u64_le(&mut logical, 40 + blocks.len() * 8, end);
        let mut physical = vec![0u8; AD1_LOGICAL_MARGIN as usize];
        physical.extend(logical);
        std::fs::write(&path, physical).unwrap();
        let mut session = test_session_for_logical_data(&path, end);
        session.segment_header.fragments_size = 16;
        let item = Item {
            id: 1,
            name: "range.bin".into(),
            item_type: 0,
            decompressed_size: len,
            zlib_metadata_addr: 32,
            metadata: vec![],
            children: vec![],
        };
        (session, item)
    }

    #[test]
    fn prefix_validates_full_block_and_reports_logical_offset() {
        let tmp = TempDir::new().unwrap();
        let mut bad = zlib_bytes(&[42; 65536]);
        *bad.last_mut().unwrap() ^= 1;
        let (mut session, item) = range_fixture(tmp.path(), &[bad], 65536);
        session.logical_header.zlib_chunk_size = 65536;
        for err in [
            session.read_file_data_range(&item, 0, 1).unwrap_err(),
            session.embedded_digests(&item).unwrap_err().error,
        ] {
            assert!(err
                .to_string()
                .contains("logical offset 128 (file offset 0)"));
        }
    }

    #[test]
    fn range_handles_a_partial_last_block_across_table_windows() {
        let tmp = TempDir::new().unwrap();
        let mut blocks = vec![zlib_bytes(b"abcd"); 1024];
        blocks.push(zlib_bytes(b"ef"));
        let (mut session, item) = range_fixture(tmp.path(), &blocks, 4098);
        let data = session.read_file_data_range(&item, 1, 4097).unwrap();
        assert_eq!(data.len(), 4097);
        assert_eq!(&data[4091..], b"abcdef");
        assert_eq!(
            session.read_file_data_range(&item, 4095, 3).unwrap(),
            b"def"
        );
        session.logical_header.zlib_chunk_size = 0;
        assert_eq!(
            session.read_file_data_range(&item, 4095, 3).unwrap(),
            b"def"
        );
    }

    #[test]
    fn embedded_error_samples_are_bounded_without_capping_error_count() {
        let tmp = TempDir::new().unwrap();
        let (mut session, mut item) = range_fixture(tmp.path(), &[b"bad".to_vec()], 4);
        item.metadata.push(Metadata {
            next_metadata_addr: 0,
            category: crate::types::HASH_INFO,
            key: MD5_HASH,
            data: b"d41d8cd98f00b204e9800998ecf8427e".to_vec(),
        });
        let mut result = EmbeddedCheck::default();
        for i in 0..513 {
            item.name = format!("{i}.bin");
            session.check_embedded_item(&item, "", &mut result).unwrap();
        }
        assert_eq!(result.unreadable, 513);
        assert_eq!(result.read_errors.len(), 512);
        assert!(result.read_errors[511].contains("511.bin"));
        assert_eq!(result.failures.len(), 512);
        assert_eq!(result.failures[511].path, "511.bin");
    }

    #[test]
    fn embedded_failure_maps_the_block_start_to_the_correct_physical_part() {
        let tmp = TempDir::new().unwrap();
        let span = segment_span(1) as usize;
        let good = zlib_bytes(b"abcd");
        let bad = b"bad!";
        // The good block spans two parts. The bad block starts 3 bytes
        // into the second part's data, after its physical header.
        let pos = span + 3;
        let end = pos + bad.len();
        let mut bytes = vec![0u8; end];
        write_u64_le(&mut bytes, 32, 2);
        write_u64_le(&mut bytes, 40, (pos - good.len()) as u64);
        write_u64_le(&mut bytes, 48, pos as u64);
        write_u64_le(&mut bytes, 56, end as u64);
        bytes[pos - good.len()..pos].copy_from_slice(&good);
        bytes[pos..].copy_from_slice(bad);
        // Folder 80 contains item 160, whose MD5 record starts at 240.
        write_u64_le(&mut bytes, 88, 160);
        bytes[120..124].copy_from_slice(&AD1_FOLDER_SIGNATURE.to_le_bytes());
        bytes[124] = 3;
        bytes[128..131].copy_from_slice(b"dir");
        write_u64_le(&mut bytes, 176, 240);
        write_u64_le(&mut bytes, 184, 32);
        write_u64_le(&mut bytes, 192, 8);
        bytes[204] = 4;
        bytes[208..212].copy_from_slice(b"file");
        bytes[248..252].copy_from_slice(&HASH_INFO.to_le_bytes());
        bytes[252..256].copy_from_slice(&MD5_HASH.to_le_bytes());
        bytes[256] = 32;
        bytes[260..292].fill(b'0');
        let write_part = |name: &str, data: &[u8]| {
            let path = tmp.path().join(name);
            let mut part = vec![0; AD1_LOGICAL_MARGIN as usize];
            part.extend_from_slice(data);
            fs::write(&path, part).unwrap();
            path
        };
        let first = write_part("split.ad1", &bytes[..span]);
        let second = write_part("split.ad2", &bytes[span..]);
        let mut session = test_session_for_logical_data(&first, span as u64);
        session.files.push(Some(File::open(second).unwrap()));
        session.file_sizes.push((end - span) as u64);
        session.segment_header.segment_number = 2;
        session.logical_header.first_item_addr = 80;
        let result = session.check_embedded_tree().unwrap();
        assert_eq!(result.unreadable, 1);
        let value = serde_json::to_value(result).unwrap();
        let row = &value["failures"][0];
        assert_eq!(row["path"], "dir/file");
        assert_eq!(row["itemAddr"], 160);
        assert_eq!(row["dataAddr"], 32);
        assert_eq!(row["size"], 8);
        assert_eq!(row["logicalOffset"], pos);
        assert_eq!(row["fileOffset"], 4);
        assert_eq!(row["segment"], 2);
        assert_eq!(row["physicalOffset"], AD1_LOGICAL_MARGIN + 3);
        assert!(!row["reason"].as_str().unwrap().contains("file offset"));
        assert!(value["readErrors"][0]
            .as_str()
            .unwrap()
            .contains("file offset 4"));
        assert_eq!(session.physical_block_start(end as u64), None);
    }

    #[test]
    fn embedded_verification_rejects_incomplete_tree_and_metadata_chains() {
        let tmp = TempDir::new().unwrap();
        let file = tmp.path().join("broken.ad1");
        for (field, addr) in [(0, 16), (0, 1024), (8, 16), (16, 1024), (16, 90)] {
            let mut data = vec![0u8; AD1_LOGICAL_MARGIN as usize + 128];
            let bytes = &mut data[AD1_LOGICAL_MARGIN as usize..];
            write_u64_le(bytes, 16 + field, addr);
            write_u64_le(bytes, 90, 90);
            fs::write(&file, data).unwrap();
            let mut session = test_session_for_logical_data(&file, 128);
            session.logical_header.first_item_addr = 16;
            assert!(session.check_embedded_tree().is_err());
        }
    }

    #[test]
    fn embedded_hashes_span_chunks_and_require_the_declared_length() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("embedded.ad1");
        let mut logical = vec![0u8; 128];
        write_u64_le(&mut logical, 32, 2);
        write_u64_le(&mut logical, 40, 128);
        logical.extend(zlib_bytes(b"abcd"));
        let next = logical.len() as u64;
        write_u64_le(&mut logical, 48, next);
        logical.extend(zlib_bytes(b"ef"));
        let end = logical.len() as u64;
        write_u64_le(&mut logical, 56, end);
        let mut data = vec![0u8; AD1_LOGICAL_MARGIN as usize];
        data.extend(logical);
        std::fs::write(&path, data).unwrap();
        let mut session = test_session_for_logical_data(&path, end);
        let mut item = Item {
            id: 1,
            name: "test".into(),
            item_type: 0,
            decompressed_size: 6,
            zlib_metadata_addr: 32,
            metadata: vec![],
            children: vec![],
        };
        assert_eq!(
            session.embedded_digests(&item).unwrap(),
            (
                compute_hash(b"abcdef", HashAlgorithm::Md5),
                compute_hash(b"abcdef", HashAlgorithm::Sha1)
            )
        );
        for size in [5, 7] {
            item.decompressed_size = size;
            assert!(session.embedded_digests(&item).is_err());
        }
    }

    #[test]
    fn test_declared_ad1_chunk_bounds_use_header_chunk_size() {
        assert_eq!(declared_ad1_chunk_start(3, 65_536).unwrap(), 196_608);
        assert_eq!(declared_ad1_chunk_end(196_608, 65_536).unwrap(), 262_144);
    }

    #[test]
    fn test_declared_ad1_chunk_bounds_reject_overflow() {
        assert!(declared_ad1_chunk_start(usize::MAX, u64::MAX).is_err());
        assert!(declared_ad1_chunk_end(u64::MAX, 1).is_err());
    }
}
