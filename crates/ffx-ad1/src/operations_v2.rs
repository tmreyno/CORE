// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! # AD1 Operations V2
//!
//! High-performance operations for AD1 containers based on libad1 C implementation.
//! Uses direct reader implementation for lazy loading without parsing entire tree upfront.
//!
//! ## Features from libad1
//! - Complete metadata extraction (MD5, SHA1, timestamps, Windows flags)
//! - All item types supported (files, folders, symlinks, placeholders, etc.)
//! - Lazy loading for tree navigation
//! - Zlib decompression with proper chunk handling
//! - Thread-safe segment access
//! - Session caching for repeated operations on same container
//! - Parallel metadata processing using rayon

use rayon::prelude::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, RwLock};
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

use super::reader_v2::{ItemHeader, MetadataEntry, SessionV2};
use super::types::*;

// =============================================================================
// Session Cache (avoid reopening AD1 files repeatedly)
// =============================================================================

/// Session cache entry with timestamp for LRU eviction
struct SessionCacheEntry {
    session: Arc<SessionV2>,
    last_access: Instant,
}

/// Session cache with automatic eviction
struct SessionCache {
    entries: HashMap<String, SessionCacheEntry>,
    max_size: usize,
    max_age: Duration,
}

impl SessionCache {
    fn new(max_size: usize, max_age_secs: u64) -> Self {
        Self {
            entries: HashMap::with_capacity(max_size),
            max_size,
            max_age: Duration::from_secs(max_age_secs),
        }
    }

    /// Get or open a session for the given path
    fn get_or_open<P: AsRef<Path>>(&mut self, path: P) -> Result<Arc<SessionV2>, Ad1Error> {
        let key = path.as_ref().to_string_lossy().to_string();
        let now = Instant::now();

        // Check cache first
        if let Some(entry) = self.entries.get_mut(&key) {
            // Check if entry is still fresh
            if now.duration_since(entry.last_access) < self.max_age {
                entry.last_access = now;
                debug!("Session cache HIT for {}", key);
                return Ok(Arc::clone(&entry.session));
            } else {
                // Entry is stale, remove it
                debug!("Session cache STALE for {}", key);
                self.entries.remove(&key);
            }
        }

        // Evict old entries if at capacity
        if self.entries.len() >= self.max_size {
            // Find oldest entry
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.last_access)
                .map(|(k, _)| k.clone());
            if let Some(oldest_key) = oldest {
                debug!("Session cache EVICT {}", oldest_key);
                self.entries.remove(&oldest_key);
            }
        }

        // Open new session
        debug!("Session cache MISS for {} - opening new session", key);
        let session = Arc::new(SessionV2::open(path)?);

        self.entries.insert(
            key.clone(),
            SessionCacheEntry {
                session: Arc::clone(&session),
                last_access: now,
            },
        );

        Ok(session)
    }

    /// Clear all cached sessions
    #[allow(dead_code)]
    fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Global session cache (max 8 sessions, 5 minute max age)
static SESSION_CACHE: LazyLock<RwLock<SessionCache>> =
    LazyLock::new(|| RwLock::new(SessionCache::new(8, 300)));

/// A directory rescan can discover new fragments without changing the first path.
pub fn invalidate_sessions_under(directory: &Path) {
    if let Ok(mut cache) = SESSION_CACHE.write() {
        cache
            .entries
            .retain(|path, _| !Path::new(path).starts_with(directory));
    }
}

/// Get a cached session or open a new one
fn get_cached_session<P: AsRef<Path>>(path: P) -> Result<Arc<SessionV2>, Ad1Error> {
    let mut cache = SESSION_CACHE
        .write()
        .map_err(|_| Ad1Error::IoError("Failed to acquire session cache lock".to_string()))?;
    cache.get_or_open(path)
}

// =============================================================================
// Container Status
// =============================================================================

/// Container status information for frontend display
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerStatus {
    /// Path to the container
    pub path: String,
    /// Total expected segments
    pub expected_segments: u32,
    /// Available segments
    pub available_segments: u32,
    /// Missing segment indices (1-based)
    pub missing_segments: Vec<u32>,
    /// Whether container is complete
    pub is_complete: bool,
    /// Human-readable status message
    pub status_message: String,
}

/// Get container status (segment availability info)
pub fn get_container_status<P: AsRef<Path>>(path: P) -> Result<ContainerStatus, Ad1Error> {
    let path_str = path.as_ref().to_string_lossy().to_string();
    // An explicit status check must observe additions, replacements and removals.
    // Refresh the same session used by subsequent tree and metadata requests.
    let session = {
        let mut cache = SESSION_CACHE
            .write()
            .map_err(|_| Ad1Error::IoError("Failed to acquire session cache lock".to_string()))?;
        cache.entries.remove(&path_str);
        cache.get_or_open(&path)?
    };
    let status = &session.segment_status;

    // Presence alone does not establish that a fragment spans its declared range.
    let truncated: Vec<_> = session
        .segments
        .iter()
        .enumerate()
        .filter_map(|(i, part)| {
            let size = part.as_ref()?.size;
            (size == 0 || (i + 1 < session.segments.len() && size < session.fragment_size))
                .then_some(i + 1)
        })
        .collect();
    let status_message = if truncated.is_empty() {
        status.status_message()
    } else if status.missing_segments.is_empty() {
        format!("Incomplete image, truncated segments {truncated:?}")
    } else {
        format!(
            "{}, truncated segments {truncated:?}",
            status.status_message()
        )
    };

    Ok(ContainerStatus {
        path: path_str,
        expected_segments: status.expected_count,
        available_segments: status.available_count,
        missing_segments: status.missing_segments.clone(),
        is_complete: status.is_complete() && truncated.is_empty(),
        status_message,
    })
}

// =============================================================================
// Metadata Constants (from libad1_definitions.h)
// =============================================================================

// Metadata category constants (from libad1_definitions.h)
const HASH_INFO: u32 = 0x01;
#[allow(dead_code)]
const ITEM_TYPE_CATEGORY: u32 = 0x02;
#[allow(dead_code)]
const ITEM_SIZE_CATEGORY: u32 = 0x03;
const WINDOWS_FLAGS: u32 = 0x04;
const TIMESTAMP: u32 = 0x05;

// Hash keys
const MD5_HASH: u32 = 0x5001;
const SHA1_HASH: u32 = 0x5002;
const ZLIB_CHUNK_ADDR_SIZE: u64 = 0x08;

// Timestamp keys
const ACCESS_TIME: u32 = 0x07;
const MODIFIED_TIME: u32 = 0x08;
const CHANGE_TIME: u32 = 0x09;

// Windows flag keys
const FLAG_ENCRYPTED: u32 = 0x0D;
const FLAG_COMPRESSED: u32 = 0x0E;
const FLAG_HIDDEN: u32 = 0x1002;
const FLAG_READ_ONLY: u32 = 0x1004;
const FLAG_ARCHIVE: u32 = 0x1005;

// Item type values (from libad1_definitions.h enum ad_item_type_value)
#[allow(dead_code)]
const REGULAR_FILE: u32 = 0x31;
#[allow(dead_code)]
const PLACEHOLDER: u32 = 0x32;
const REGULAR_FOLDER: u32 = 0x33;
#[allow(dead_code)]
const FILESYSTEM_METADATA: u32 = 0x34;
const FOLDER: u32 = 0x05; // AD1_FOLDER_SIGNATURE
#[allow(dead_code)]
const FILESLACK: u32 = 0x36;
#[allow(dead_code)]
const SYMLINK: u32 = 0x39;

// =============================================================================
// On-Demand Metadata Loading
// =============================================================================

fn checked_zlib_chunk_table_entry_addr(base: u64, index: u64) -> Option<u64> {
    let slot = index.checked_add(1)?;
    let offset = slot.checked_mul(ZLIB_CHUNK_ADDR_SIZE)?;
    base.checked_add(offset)
}

fn checked_chunk_address_capacity(chunk_count: u64) -> Result<usize, Ad1Error> {
    let address_count = chunk_count
        .checked_add(1)
        .ok_or_else(|| Ad1Error::InvalidFormat("AD1 chunk count overflow".to_string()))?;
    usize::try_from(address_count)
        .map_err(|_| Ad1Error::InvalidFormat("AD1 chunk table exceeds memory limits".to_string()))
}

fn checked_decompressed_capacity(size: u64) -> Result<usize, Ad1Error> {
    usize::try_from(size).map_err(|_| {
        Ad1Error::InvalidFormat("AD1 decompressed size exceeds memory limits".to_string())
    })
}

fn checked_chunk_span(start: u64, end: u64) -> Result<u64, Ad1Error> {
    end.checked_sub(start).ok_or_else(|| {
        Ad1Error::InvalidFormat("AD1 zlib chunk addresses are out of order".to_string())
    })
}

fn ensure_decompressed_size(
    item_name: &str,
    actual: usize,
    expected: usize,
) -> Result<(), Ad1Error> {
    if actual == expected {
        return Ok(());
    }

    Err(Ad1Error::DecompressionError(format!(
        "Item '{}' decompressed size mismatch: expected {}, got {}",
        item_name, expected, actual
    )))
}

/// Get metadata for a specific item by address (on-demand loading)
///
/// This is used to load hashes, timestamps, and attributes for items
/// that were initially loaded without metadata (via build_tree_entry_fast).
pub fn get_item_metadata<P: AsRef<Path>>(
    path: P,
    item_addr: u64,
) -> Result<super::types::ItemMetadata, Ad1Error> {
    debug!(
        "get_item_metadata: loading metadata for item at addr=0x{:x}",
        item_addr
    );

    let session = get_cached_session(&path)?;
    let item = session.read_item_at(item_addr)?;

    // Read metadata if available
    let metadata = if item.first_metadata_addr != 0 {
        match session.read_metadata_chain(item.first_metadata_addr) {
            Ok(meta) => Some(meta),
            Err(e) => {
                warn!(
                    "Failed to read metadata for item at 0x{:x}: {}",
                    item_addr, e
                );
                None
            }
        }
    } else {
        None
    };

    // Extract metadata info
    let info = extract_metadata_info(&metadata);

    // Convert timestamps to ISO 8601
    let created = info.created_time.map(|ts| {
        chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_else(|| ts.to_string())
    });

    let accessed = info.accessed_time.map(|ts| {
        chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_else(|| ts.to_string())
    });

    let modified = info.modified_time.map(|ts| {
        chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_else(|| ts.to_string())
    });

    let attributes = if info.flags.is_empty() {
        None
    } else {
        Some(info.flags)
    };

    Ok(super::types::ItemMetadata {
        item_addr,
        md5_hash: info.md5_hash,
        sha1_hash: info.sha1_hash,
        created,
        accessed,
        modified,
        attributes,
    })
}

/// Get metadata for multiple items in parallel (batch on-demand loading)
pub fn get_items_metadata<P: AsRef<Path>>(
    path: P,
    item_addrs: &[u64],
) -> Result<Vec<super::types::ItemMetadata>, Ad1Error> {
    debug!(
        "get_items_metadata: loading metadata for {} items",
        item_addrs.len()
    );

    let session = get_cached_session(&path)?;

    // Process in parallel for better performance
    let results: Vec<super::types::ItemMetadata> = item_addrs
        .par_iter()
        .filter_map(|&addr| match session.read_item_at(addr) {
            Ok(item) => {
                let metadata = if item.first_metadata_addr != 0 {
                    session.read_metadata_chain(item.first_metadata_addr).ok()
                } else {
                    None
                };

                let info = extract_metadata_info(&metadata);

                Some(super::types::ItemMetadata {
                    item_addr: addr,
                    md5_hash: info.md5_hash,
                    sha1_hash: info.sha1_hash,
                    created: info.created_time.and_then(|ts| {
                        chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
                            .map(|dt| dt.to_rfc3339())
                    }),
                    accessed: info.accessed_time.and_then(|ts| {
                        chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
                            .map(|dt| dt.to_rfc3339())
                    }),
                    modified: info.modified_time.and_then(|ts| {
                        chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
                            .map(|dt| dt.to_rfc3339())
                    }),
                    attributes: if info.flags.is_empty() {
                        None
                    } else {
                        Some(info.flags)
                    },
                })
            }
            Err(e) => {
                warn!("Failed to read item at 0x{:x}: {}", addr, e);
                None
            }
        })
        .collect();

    debug!(
        "get_items_metadata: loaded {} of {} items",
        results.len(),
        item_addrs.len()
    );
    Ok(results)
}

// =============================================================================
// Root Children Loading
// =============================================================================

/// Get root children of AD1 container using V2 reader (lazy loading)
///
/// Optimizations:
/// - Uses cached sessions to avoid reopening files
/// - First pass: collect all item headers (fast, sequential read)
/// - Second pass: parallel metadata extraction using rayon
pub fn get_root_children<P: AsRef<Path>>(path: P) -> Result<Vec<TreeEntry>, Ad1Error> {
    let start_time = Instant::now();
    debug!("get_root_children_v2: using V2 reader with parallel metadata processing");

    // Use cached session
    let session = get_cached_session(&path)?;

    // Read root items starting from first_item_addr
    let first_addr = session.logical_header.first_item_addr;
    debug!(
        "get_root_children_v2: first_item_addr=0x{:X} ({} decimal), fragment_size={}",
        first_addr, first_addr, session.fragment_size
    );

    if first_addr == 0 {
        return Ok(Vec::new());
    }

    // PHASE 1: Collect all item headers (fast sequential read, no metadata)
    let phase1_start = Instant::now();
    let mut items: Vec<ItemHeader> = Vec::new();
    let mut current_addr = first_addr;

    while current_addr != 0 {
        let item = session.read_item_at(current_addr)?;
        current_addr = item.next_item_addr;
        items.push(item);
    }

    let phase1_time = phase1_start.elapsed();
    info!(
        "get_root_children_v2: Phase 1 collected {} items in {:?}",
        items.len(),
        phase1_time
    );

    // PHASE 2: Build tree entries with parallel metadata extraction
    let phase2_start = Instant::now();

    // For small item counts, use sequential processing (avoid rayon overhead)
    let entries: Vec<TreeEntry> = if items.len() < 10 {
        items
            .iter()
            .filter_map(|item| build_tree_entry(&session, item, "").ok())
            .collect()
    } else {
        // Use parallel processing for larger item counts
        items
            .par_iter()
            .filter_map(|item| build_tree_entry_fast(&session, item, "").ok())
            .collect()
    };

    let phase2_time = phase2_start.elapsed();
    let total_time = start_time.elapsed();

    info!(
        "get_root_children_v2: Phase 2 built {} entries in {:?} (total: {:?})",
        entries.len(),
        phase2_time,
        total_time
    );

    Ok(entries)
}

/// Get children at specific address with parent path (lazy loading)
pub fn get_children_at_addr<P: AsRef<Path>>(
    path: P,
    addr: u64,
    parent_path: &str,
) -> Result<Vec<TreeEntry>, Ad1Error> {
    debug!(
        "get_children_at_addr_v2: addr=0x{:x}, parent={}",
        addr, parent_path
    );

    if addr == 0 {
        return get_root_children(path);
    }

    // Use cached session
    let session = get_cached_session(&path)?;

    // Read the parent item to get first_child_addr
    let parent_item = session.read_item_at(addr)?;

    if parent_item.first_child_addr == 0 {
        return Ok(Vec::new());
    }

    // PHASE 1: Collect all item headers (fast sequential read)
    let mut items: Vec<ItemHeader> = Vec::new();
    let mut current_addr = parent_item.first_child_addr;

    while current_addr != 0 {
        let item = session.read_item_at(current_addr)?;
        current_addr = item.next_item_addr;
        items.push(item);
    }

    // PHASE 2: Build tree entries (parallel for large sets)
    let entries: Vec<TreeEntry> = if items.len() < 10 {
        items
            .iter()
            .filter_map(|item| build_tree_entry(&session, item, parent_path).ok())
            .collect()
    } else {
        items
            .par_iter()
            .filter_map(|item| build_tree_entry_fast(&session, item, parent_path).ok())
            .collect()
    };

    debug!("get_children_at_addr_v2: found {} children", entries.len());
    Ok(entries)
}

/// Build TreeEntry from ItemHeader
fn build_tree_entry(
    session: &SessionV2,
    item: &ItemHeader,
    parent_path: &str,
) -> Result<TreeEntry, Ad1Error> {
    // Check if directory using all folder types from libad1
    let is_dir = matches!(item.item_type, FOLDER | REGULAR_FOLDER);

    // Build full path - no leading slash for root items
    let path = if parent_path.is_empty() {
        item.name.clone()
    } else {
        format!("{}/{}", parent_path, item.name)
    };

    // Read metadata if available
    let metadata = if item.first_metadata_addr != 0 {
        match session.read_metadata_chain(item.first_metadata_addr) {
            Ok(meta) => Some(meta),
            Err(e) => {
                warn!("Failed to read metadata for {}: {}", item.name, e);
                None
            }
        }
    } else {
        None
    };

    // Extract all metadata information (hashes, timestamps, attributes)
    let metadata_info = extract_metadata_info(&metadata);

    // Convert timestamps to ISO 8601 strings
    let created = metadata_info.created_time.map(|ts| {
        chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_else(|| ts.to_string())
    });

    let accessed = metadata_info.accessed_time.map(|ts| {
        chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_else(|| ts.to_string())
    });

    let modified = metadata_info.modified_time.map(|ts| {
        chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_else(|| ts.to_string())
    });

    // Build attributes string from Windows flags
    let attributes = if metadata_info.flags.is_empty() {
        None
    } else {
        Some(metadata_info.flags)
    };

    Ok(TreeEntry {
        name: item.name.clone(),
        path,
        is_dir,
        size: item.decompressed_size,
        item_type: item.item_type,
        first_child_addr: if item.first_child_addr != 0 {
            Some(item.first_child_addr)
        } else {
            None
        },
        data_addr: if item.zlib_metadata_addr != 0 {
            Some(item.zlib_metadata_addr)
        } else {
            None
        },
        item_addr: Some(item.offset),
        compressed_size: None, // Not easily available without reading zlib metadata
        data_end_addr: None,
        metadata_addr: if item.first_metadata_addr != 0 {
            Some(item.first_metadata_addr)
        } else {
            None
        },
        md5_hash: metadata_info.md5_hash,
        sha1_hash: metadata_info.sha1_hash,
        created,
        accessed,
        modified,
        attributes,
        child_count: None,
    })
}

/// Build TreeEntry from ItemHeader WITHOUT reading metadata (fast version)
///
/// This version skips metadata extraction for faster initial tree loading.
/// Metadata (hashes, timestamps, attributes) can be loaded on-demand later.
fn build_tree_entry_fast(
    _session: &SessionV2,
    item: &ItemHeader,
    parent_path: &str,
) -> Result<TreeEntry, Ad1Error> {
    // Check if directory using all folder types from libad1
    let is_dir = matches!(item.item_type, FOLDER | REGULAR_FOLDER);

    // Build full path - no leading slash for root items
    let path = if parent_path.is_empty() {
        item.name.clone()
    } else {
        format!("{}/{}", parent_path, item.name)
    };

    // Return entry without metadata - it will be loaded on-demand when needed
    Ok(TreeEntry {
        name: item.name.clone(),
        path,
        is_dir,
        size: item.decompressed_size,
        item_type: item.item_type,
        first_child_addr: if item.first_child_addr != 0 {
            Some(item.first_child_addr)
        } else {
            None
        },
        data_addr: if item.zlib_metadata_addr != 0 {
            Some(item.zlib_metadata_addr)
        } else {
            None
        },
        item_addr: Some(item.offset),
        compressed_size: None,
        data_end_addr: None,
        metadata_addr: if item.first_metadata_addr != 0 {
            Some(item.first_metadata_addr)
        } else {
            None
        },
        // Skip metadata extraction for performance
        md5_hash: None,
        sha1_hash: None,
        created: None,
        accessed: None,
        modified: None,
        attributes: None,
        child_count: None,
    })
}

// =============================================================================
// Metadata Extraction Types
// =============================================================================

/// Metadata extraction result structure with builder pattern
#[derive(Debug, Clone, Default)]
struct MetadataInfo {
    created_time: Option<i64>,
    accessed_time: Option<i64>,
    modified_time: Option<i64>,
    md5_hash: Option<String>,
    sha1_hash: Option<String>,
    flags: Vec<String>,
}

impl MetadataInfo {
    /// Create new empty metadata info
    #[inline]
    fn new() -> Self {
        Self::default()
    }

    /// Check if any hash is present
    #[inline]
    #[allow(dead_code)]
    fn has_hash(&self) -> bool {
        self.md5_hash.is_some() || self.sha1_hash.is_some()
    }

    /// Check if any timestamp is present
    #[inline]
    #[allow(dead_code)]
    fn has_timestamps(&self) -> bool {
        self.created_time.is_some() || self.accessed_time.is_some() || self.modified_time.is_some()
    }

    /// Check if any flags are set
    #[inline]
    #[allow(dead_code)]
    fn has_flags(&self) -> bool {
        !self.flags.is_empty()
    }
}

/// Extract comprehensive metadata information from metadata chain
/// Based on libad1_definitions.h categories and keys
fn extract_metadata_info(metadata: &Option<Vec<MetadataEntry>>) -> MetadataInfo {
    let mut info = MetadataInfo::new();

    let Some(meta_list) = metadata else {
        return info;
    };

    for entry in meta_list {
        match entry.category {
            // HASH_INFO category (0x01)
            HASH_INFO => match entry.key {
                MD5_HASH if entry.data.len() >= 16 => {
                    info.md5_hash = crate::utils::decode_digest(&entry.data, MD5_HASH);
                }
                SHA1_HASH if entry.data.len() >= 20 => {
                    info.sha1_hash = crate::utils::decode_digest(&entry.data, SHA1_HASH);
                }
                _ => {}
            },

            // TIMESTAMP category (0x05)
            TIMESTAMP => {
                if entry.data.len() >= 8 {
                    let timestamp = u64::from_le_bytes([
                        entry.data[0],
                        entry.data[1],
                        entry.data[2],
                        entry.data[3],
                        entry.data[4],
                        entry.data[5],
                        entry.data[6],
                        entry.data[7],
                    ]);

                    // Convert Windows FILETIME to Unix timestamp
                    // FILETIME is 100-nanosecond intervals since January 1, 1601 UTC
                    const FILETIME_EPOCH_DIFF: u64 = 116444736000000000;

                    if timestamp > FILETIME_EPOCH_DIFF {
                        let unix_time = (timestamp - FILETIME_EPOCH_DIFF) / 10000000;

                        match entry.key {
                            ACCESS_TIME => {
                                info.accessed_time = Some(unix_time as i64);
                            }
                            MODIFIED_TIME => {
                                info.modified_time = Some(unix_time as i64);
                            }
                            CHANGE_TIME if info.created_time.is_none() => {
                                // Change time - could be used as created if needed
                                info.created_time = Some(unix_time as i64);
                            }
                            _ => {}
                        }
                    }
                }
            }

            // WINDOWS_FLAGS category (0x04)
            WINDOWS_FLAGS => {
                // Check if flag is set (non-zero data)
                let is_set = entry.data.iter().any(|&b| b != 0);

                if is_set {
                    let flag_name = match entry.key {
                        FLAG_ENCRYPTED => "Encrypted",
                        FLAG_COMPRESSED => "Compressed",
                        FLAG_HIDDEN => "Hidden",
                        FLAG_READ_ONLY => "Read-Only",
                        FLAG_ARCHIVE => "Archive",
                        _ => continue,
                    };
                    info.flags.push(flag_name.to_string());
                }
            }

            // ITEM_TYPE_CATEGORY (0x02), ITEM_SIZE_CATEGORY (0x03)
            // These are informational but we get size from item header
            _ => {}
        }
    }

    info
}

/// Read file data with decompression
pub fn read_file_data<P: AsRef<Path>>(path: P, item_addr: u64) -> Result<Vec<u8>, Ad1Error> {
    let session = SessionV2::open(path)?;
    let item = session.read_item_at(item_addr)?;

    if item.decompressed_size == 0 {
        return Ok(Vec::new());
    }

    if item.zlib_metadata_addr == 0 {
        return Err(Ad1Error::InvalidFormat(
            "Item has size but no zlib metadata".to_string(),
        ));
    }

    decompress_file_data(&session, &item)
}

/// Decompress file data from zlib chunks (public for hash_v2 and extract_v2)
pub fn decompress_file_data(session: &SessionV2, item: &ItemHeader) -> Result<Vec<u8>, Ad1Error> {
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    // Empty files return immediately
    if item.decompressed_size == 0 {
        return Ok(Vec::new());
    }

    if item.zlib_metadata_addr == 0 {
        return Err(Ad1Error::InvalidFormat(format!(
            "Item '{}' has size but no zlib metadata",
            item.name
        )));
    }

    // Item addresses are local to one image. Read from this session even when
    // another image (or an earlier version) used the exact same address.
    // Read chunk count
    let chunk_count = session.read_u64_at(item.zlib_metadata_addr)?;

    debug!(
        "Decompressing {} chunks for {} (size: {})",
        chunk_count, item.name, item.decompressed_size
    );

    // Read chunk addresses
    let mut chunk_addrs = Vec::with_capacity(checked_chunk_address_capacity(chunk_count)?);
    for i in 0..=chunk_count {
        let addr_offset = checked_zlib_chunk_table_entry_addr(item.zlib_metadata_addr, i)
            .ok_or_else(|| {
                Ad1Error::InvalidFormat(format!(
                    "Item '{}' has overflowed zlib chunk table address",
                    item.name
                ))
            })?;
        let addr = session.read_u64_at(addr_offset)?;
        chunk_addrs.push(addr);
    }

    // Decompress all chunks
    let expected_decompressed_size = checked_decompressed_capacity(item.decompressed_size)?;
    let mut decompressed = Vec::with_capacity(expected_decompressed_size);

    for (i, chunk_pair) in chunk_addrs.windows(2).enumerate() {
        let chunk_start = chunk_pair[0];
        let chunk_size = checked_chunk_span(chunk_start, chunk_pair[1]).map_err(|_| {
            Ad1Error::InvalidFormat(format!(
                "Item '{}' has reversed zlib chunk addresses at index {}",
                item.name, i
            ))
        })?;

        // Read compressed chunk
        let compressed = session.arbitrary_read(chunk_start, chunk_size)?;

        // Decompress using zlib
        let mut decoder = ZlibDecoder::new(&compressed[..]);
        let mut chunk_data = Vec::new();
        decoder.read_to_end(&mut chunk_data).map_err(|e| {
            Ad1Error::DecompressionError(format!("Chunk {} decompression failed: {}", i, e))
        })?;

        decompressed.extend_from_slice(&chunk_data);
    }

    ensure_decompressed_size(&item.name, decompressed.len(), expected_decompressed_size)?;

    Ok(decompressed)
}

/// Get item info by address
pub fn get_item_info<P: AsRef<Path>>(path: P, addr: u64) -> Result<TreeEntry, Ad1Error> {
    let session = SessionV2::open(path)?;
    let item = session.read_item_at(addr)?;

    // Build entry without parent path (will use item name only)
    build_tree_entry(&session, &item, "")
}

/// Verify file hash
pub fn verify_item_hash<P: AsRef<Path>>(path: P, item_addr: u64) -> Result<bool, Ad1Error> {
    let session = SessionV2::open(path)?;
    let item = session.read_item_at(item_addr)?;

    // Read metadata to get stored hash
    let metadata = if item.first_metadata_addr != 0 {
        session.read_metadata_chain(item.first_metadata_addr)?
    } else {
        return Err(Ad1Error::InvalidFormat("No metadata found".to_string()));
    };

    // Find MD5 hash in metadata
    let stored_md5 = metadata.iter().find_map(|m| {
        if m.category == 0x01 && m.key == 0x5001 {
            crate::utils::decode_digest(&m.data, MD5_HASH)
        } else {
            None
        }
    });

    let stored_md5 =
        stored_md5.ok_or_else(|| Ad1Error::InvalidFormat("No MD5 hash in metadata".to_string()))?;

    // Decompress and hash file data
    use md5::Digest;
    use md5::Md5;

    let data = decompress_file_data(&session, &item)?;
    let mut hasher = Md5::new();
    hasher.update(&data);
    let result = hasher.finalize();
    let computed_md5 = format!("{:x}", result);

    Ok(stored_md5.eq_ignore_ascii_case(&computed_md5))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_tracks_restored_and_removed_part_at_same_path() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("image.ad1");
        let second = first.with_extension("ad2");
        let mut segment = vec![0u8; 65536];
        segment[..15].copy_from_slice(b"ADSEGMENTEDFILE");
        segment[512..526].copy_from_slice(b"ADLOGICALIMAGE");
        for (pos, value) in [
            (24, 1u32),
            (28, 2),
            (34, 1),
            (40, 512),
            (528, 4),
            (536, 65536),
        ] {
            segment[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
        }
        std::fs::write(&first, &segment).unwrap();
        assert_eq!(get_container_status(&first).unwrap().missing_segments, [2]);
        segment[24] = 2;
        std::fs::write(&second, &segment).unwrap();
        assert!(get_container_status(&first).unwrap().is_complete);
        assert!(get_cached_session(&first).unwrap().segments[1].is_some());
        std::fs::remove_file(second).unwrap();
        assert_eq!(get_container_status(&first).unwrap().missing_segments, [2]);
        invalidate_sessions_under(dir.path());
    }

    #[test]
    fn identical_item_offsets_do_not_share_bytes_between_images() {
        use flate2::{write::ZlibEncoder, Compression};
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        for (name, contents) in [("first.ad1", b"first"), ("other.ad1", b"other")] {
            let mut compressed = ZlibEncoder::new(Vec::new(), Compression::fast());
            compressed.write_all(contents).unwrap();
            let payload = compressed.finish().unwrap();
            // One segment, logical header at 512, item at 256 and chunk table at 384.
            let mut image = vec![0u8; 512 + 408];
            image[..15].copy_from_slice(b"ADSEGMENTEDFILE");
            image[512..526].copy_from_slice(b"ADLOGICALIMAGE");
            for (pos, value) in [
                (24, 1u32),
                (28, 1),
                (34, 1),
                (40, 512),
                (528, 4),
                (536, 65536),
                (812, 1),
            ] {
                image[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
            }
            image[816] = b'x';
            for (pos, value) in [
                (548, 256u64),
                (792, 384),
                (800, contents.len() as u64),
                (896, 1),
                (904, 408),
                (912, 408 + payload.len() as u64),
            ] {
                image[pos..pos + 8].copy_from_slice(&value.to_le_bytes());
            }
            image.extend(payload);
            let path = dir.path().join(name);
            std::fs::write(&path, image).unwrap();
            assert_eq!(read_file_data(&path, 256).unwrap(), contents);
        }
    }

    #[test]
    fn test_checked_zlib_chunk_table_entry_addr_valid() {
        assert_eq!(checked_zlib_chunk_table_entry_addr(0x40, 0), Some(0x48));
    }

    #[test]
    fn test_checked_zlib_chunk_table_entry_addr_overflow() {
        assert_eq!(checked_zlib_chunk_table_entry_addr(u64::MAX, 0), None);
        assert_eq!(checked_zlib_chunk_table_entry_addr(8, u64::MAX), None);
    }

    #[test]
    fn test_checked_chunk_address_capacity_overflow() {
        assert!(checked_chunk_address_capacity(u64::MAX).is_err());
    }

    #[test]
    fn test_checked_decompressed_capacity_overflow() {
        #[cfg(target_pointer_width = "64")]
        assert_eq!(checked_decompressed_capacity(u64::MAX).unwrap(), usize::MAX);

        #[cfg(not(target_pointer_width = "64"))]
        assert!(
            checked_decompressed_capacity((usize::MAX as u64).checked_add(1).unwrap()).is_err()
        );
    }

    #[test]
    fn test_checked_chunk_span_rejects_reversed_addresses() {
        assert!(checked_chunk_span(10, 5).is_err());
    }

    #[test]
    fn test_ensure_decompressed_size_accepts_exact_match() {
        assert!(ensure_decompressed_size("file.bin", 16, 16).is_ok());
    }

    #[test]
    fn test_ensure_decompressed_size_rejects_short_output() {
        let err = ensure_decompressed_size("file.bin", 15, 16).unwrap_err();
        assert!(matches!(err, Ad1Error::DecompressionError(_)));
        assert!(err.to_string().contains("expected 16, got 15"));
    }

    #[test]
    fn test_ensure_decompressed_size_rejects_overlong_output() {
        let err = ensure_decompressed_size("file.bin", 17, 16).unwrap_err();
        assert!(matches!(err, Ad1Error::DecompressionError(_)));
        assert!(err.to_string().contains("expected 16, got 17"));
    }
}
