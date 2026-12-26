// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Background indexing worker for the Tantivy search engine.
//!
//! Crawls container file trees (AD1, L01, Archive, VFS/E01/Raw, UFED) and
//! indexes filenames, metadata, and optionally extracted text content.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use tracing::{debug, info, warn};

use crate::ad1;
use crate::archive;
use crate::common::{
    extract_normalized_artifact, read_range_fully, ArtifactExtractionOptions, EvidenceByteSource,
    EvidenceSourceRef, EvidenceSourceResult, LocalFileByteSource, NormalizedArtifact,
};
use crate::containers::{open_container_entry_source_with_options, ContainerEntrySourceOptions};
use crate::ewf;
use crate::raw;
use crate::viewer::document::binary::{
    analyze_binary_bytes, BinaryFormat, BinaryInfo, LinuxModuleInfo,
};

pub(crate) mod checkpoint;
pub mod upgrade;

use super::{classify_extension, is_text_eligible, SearchIndex};

// =============================================================================
// Progress & Cancellation
// =============================================================================

/// Progress data emitted during indexing.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexProgress {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress_id: Option<String>,
    pub resumed: u64,
    pub checkpoint_error: bool,
    pub container_path: String,
    pub phase: IndexPhase,
    pub files_indexed: u64,
    pub files_total: u64,
    pub content_extracted: u64,
    pub current_file: String,
    pub percent: f64,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IndexPhase {
    Scanning,
    IndexingMetadata,
    ExtractingContent,
    Committing,
    Done,
}

/// Shared state for tracking indexing progress.
pub struct IndexingState {
    checkpoint: std::sync::Mutex<Option<checkpoint::Checkpoint>>,
    pub resumed: AtomicU64,
    pub checkpoint_error: AtomicBool,
    pub files_indexed: AtomicU64,
    pub files_total: AtomicU64,
    pub content_extracted: AtomicU64,
    pub content_errors: AtomicU64,
    unreadable_paths: std::sync::Mutex<Vec<String>>,
    pub cancel: std::sync::Arc<AtomicBool>,
    paused: std::sync::Mutex<bool>,
    wake: std::sync::Condvar,
    emit: Option<Box<dyn Fn(IndexProgress) + Send + Sync>>,
}

impl Default for IndexingState {
    fn default() -> Self {
        Self {
            checkpoint: Default::default(),
            resumed: AtomicU64::new(0),
            checkpoint_error: AtomicBool::new(false),
            files_indexed: AtomicU64::new(0),
            files_total: AtomicU64::new(0),
            content_extracted: AtomicU64::new(0),
            content_errors: AtomicU64::new(0),
            unreadable_paths: Default::default(),
            cancel: std::sync::Arc::new(AtomicBool::new(false)),
            paused: Default::default(),
            wake: Default::default(),
            emit: None,
        }
    }
}

impl IndexingState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_progress(emit: impl Fn(IndexProgress) + Send + Sync + 'static) -> Self {
        Self {
            emit: Some(Box::new(emit)),
            ..Self::default()
        }
    }

    /// The same window can open another case while this worker winds down.
    /// Tag even aggregate and terminal events, which may carry no source path.
    pub(crate) fn with_job_progress(
        closed: Arc<AtomicBool>,
        progress_id: Option<String>,
        emit: impl Fn(IndexProgress) + Send + Sync + 'static,
    ) -> Self {
        Self::with_progress(move |mut progress| {
            if !closed.load(Ordering::Acquire) {
                progress.progress_id = progress_id.clone();
                emit(progress);
            }
        })
    }

    pub(crate) fn report_progress(&self, path: &str, phase: IndexPhase, current: &str) {
        if let Some(emit) = &self.emit {
            let mut progress = self.progress(path, phase, current);
            if matches!(progress.phase, IndexPhase::Done) {
                progress.percent = 100.0;
            }
            emit(progress);
        }
    }

    fn record_read_error(&self, path: &str) {
        self.content_errors.fetch_add(1, Ordering::Relaxed);
        let mut examples = self
            .unreadable_paths
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if examples.len() < 3 {
            // Keep the filename visible even for deeply nested evidence.
            let start = path.char_indices().rev().nth(159).map_or(0, |(i, _)| i);
            let tail: String = path[start..]
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            examples.push(if start == 0 {
                tail
            } else {
                format!("…{tail}")
            });
        }
    }

    fn take_read_warning(&self, count: u64) -> String {
        let examples = std::mem::take(
            &mut *self
                .unreadable_paths
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
        );
        let noun = if count == 1 { "entry" } else { "entries" };
        let more = count.saturating_sub(examples.len() as u64);
        let suffix = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        format!(
            "could not read content for {count} {noun} ({}){suffix}",
            examples.join(", ")
        )
    }

    fn stream_progress(&self, path: &str, content: bool, current: &str) {
        if let Some(emit) = &self.emit {
            let phase = if content {
                IndexPhase::ExtractingContent
            } else {
                IndexPhase::IndexingMetadata
            };
            // Crawling and indexing happen together. Keep both counters
            // cumulative across images, without implying a known total.
            let mut progress = self.progress(path, phase, current);
            progress.files_total = 0;
            progress.percent = 0.0;
            emit(progress);
        }
    }

    pub(crate) fn control(&self, action: &str) -> Result<(), String> {
        let mut paused = self.paused.lock().unwrap_or_else(|e| e.into_inner());
        if self.cancel.load(Ordering::Acquire) {
            return Err("Indexing has stopped".into());
        }
        match action {
            "pause" => *paused = true,
            "resume" => *paused = false,
            "cancel" => {
                self.cancel.store(true, Ordering::Release);
                *paused = false;
            }
            _ => return Err("Unknown indexing action".into()),
        }
        self.wake.notify_all();
        drop(paused);
        if action != "resume" {
            self.flush_checkpoint();
        }
        Ok(())
    }

    // Only the background worker waits here, between entries and outside
    // the writer lock. The command thread can always resume or cancel it.
    pub fn is_cancelled(&self) -> bool {
        let mut paused = self.paused.lock().unwrap_or_else(|e| e.into_inner());
        while *paused && !self.cancel.load(Ordering::Acquire) {
            paused = self.wake.wait(paused).unwrap_or_else(|e| e.into_inner());
        }
        self.cancel.load(Ordering::Acquire)
    }

    pub fn progress(
        &self,
        container_path: &str,
        phase: IndexPhase,
        current: &str,
    ) -> IndexProgress {
        let total = self.files_total.load(Ordering::Relaxed);
        let indexed = self.files_indexed.load(Ordering::Relaxed);
        let percent = if total > 0 {
            (indexed as f64 / total as f64) * 100.0
        } else {
            0.0
        };
        IndexProgress {
            progress_id: None,
            resumed: self.resumed.load(Ordering::Relaxed),
            checkpoint_error: self.checkpoint_error.load(Ordering::Relaxed),
            container_path: container_path.to_string(),
            phase,
            files_indexed: indexed,
            files_total: total,
            content_extracted: self.content_extracted.load(Ordering::Relaxed),
            current_file: current.to_string(),
            percent,
        }
    }
}

// =============================================================================
// Entry types for crawling
// =============================================================================

/// A file entry discovered during crawling (before indexing).
#[derive(Debug, Clone)]
struct CrawledEntry {
    /// Unique ID (container_path + entry_path)
    doc_id: String,
    /// Container file path
    container_path: String,
    /// Container type (e.g., "ad1", "e01", "zip")
    container_type: String,
    /// Path within the container
    entry_path: String,
    /// Filename
    filename: String,
    /// File extension (lowercase, no dot)
    extension: String,
    /// File size in bytes
    size: u64,
    /// Last modified timestamp (unix)
    modified: i64,
    /// Is this a directory?
    is_dir: bool,
    /// File category
    category: String,
    /// Only a successful live VFS lookup can confirm an empty data stream.
    /// A zero from a missing size hint still requires opening the source.
    empty_stream: bool,
    /// Is this entry text-eligible for content extraction?
    text_eligible: bool,
    data_addr: Option<u64>,
}

// =============================================================================
// Container Crawling — enumerate all files across container types
// =============================================================================

/// Crawl files from an AD1 container.
fn crawl_ad1_recursive(
    container_path: &str,
    items: &[ad1::TreeEntry],
    stream: &mut EntryStream,
    state: &IndexingState,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_SEARCH_CRAWL_DEPTH {
        return Err("AD1 folder depth exceeds the search limit".into());
    }
    for item in items {
        if !stream.ready(state) {
            return Ok(());
        }
        let ext = Path::new(&item.name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let category = classify_extension(&ext);

        (stream.visit)(&CrawledEntry {
            data_addr: item.data_addr,
            // NTFS images can contain live and deleted items with identical
            // paths. Keep their addresses for both upserts and opening hits.
            doc_id: format!(
                "ad1-item:{}:{}:{}:{}",
                item.item_addr
                    .filter(|&a| a != 0)
                    .ok_or_else(|| { format!("Missing AD1 item address for {}", item.path) })?,
                item.data_addr.unwrap_or(0),
                item.metadata_addr.unwrap_or(0),
                container_path
            ),
            container_path: container_path.to_string(),
            container_type: "ad1".to_string(),
            entry_path: item.path.clone(),
            filename: item.name.clone(),
            extension: ext.clone(),
            size: item.size,
            modified: parse_timestamp_opt(item.modified.as_deref()),
            is_dir: item.is_dir,
            category: category.to_string(),
            empty_stream: false,
            text_eligible: !item.is_dir && is_text_eligible(category),
        })?;
        stream.seen += 1;

        // Recurse into children
        if item.is_dir && item.first_child_addr.is_some_and(|addr| addr != 0) {
            let parent = item
                .item_addr
                .filter(|&addr| addr != 0)
                .ok_or_else(|| format!("Missing AD1 directory address for {}", item.path))?;
            let children = ad1::get_children_at_addr_v2(container_path, parent, &item.path)
                .map_err(|error| error.to_string())?;
            crawl_ad1_recursive(container_path, &children, stream, state, depth + 1)?;
        }
    }
    Ok(())
}

/// Crawl files from an L01 container.
fn crawl_l01(container_path: &str) -> Result<Vec<CrawledEntry>, String> {
    let tree = ewf::parse_l01_file_tree(container_path)
        .map_err(|e| format!("Failed to parse L01: {}", e))?;

    let mut entries = Vec::new();
    for entry in &tree.entries {
        let ext = Path::new(&entry.name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let category = classify_extension(&ext);

        entries.push(CrawledEntry {
            data_addr: None,
            doc_id: format!("{}:{}", container_path, entry.path),
            container_path: container_path.to_string(),
            container_type: "l01".to_string(),
            entry_path: entry.path.clone(),
            filename: entry.name.clone(),
            extension: ext.clone(),
            size: entry.size,
            modified: entry.modification_time,
            is_dir: entry.is_directory,
            category: category.to_string(),
            empty_stream: false,
            text_eligible: !entry.is_directory && is_text_eligible(category),
        });
    }
    Ok(entries)
}

/// Crawl files from an Archive container (ZIP, 7z, TAR, RAR, etc.).
fn crawl_archive(container_path: &str) -> Result<Vec<CrawledEntry>, String> {
    let entries_list = archive::libarchive_list_all(container_path)
        .map_err(|e| format!("Failed to list archive: {}", e))?;

    let mut entries = Vec::new();
    for item in &entries_list {
        let ext = Path::new(&item.path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let category = classify_extension(&ext);
        let filename = Path::new(&item.path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&item.path)
            .to_string();

        entries.push(CrawledEntry {
            data_addr: None,
            doc_id: format!("{}:{}", container_path, item.path),
            container_path: container_path.to_string(),
            container_type: "archive".to_string(),
            entry_path: item.path.clone(),
            filename,
            extension: ext.clone(),
            size: item.size,
            modified: item.mtime.unwrap_or(0),
            is_dir: item.is_dir,
            category: category.to_string(),
            empty_stream: false,
            text_eligible: !item.is_dir && is_text_eligible(category),
        });
    }
    Ok(entries)
}

/// Crawl files from a VFS (E01 / Raw disk image with filesystem).
// Stream disk-image and AD1 entries directly into Tantivy's bounded writer. The
// traversal budget protects against cycles and malformed directory trees
// without retaining hundreds of thousands of paths in a second in-memory list.
const MAX_STREAM_ENTRIES: usize = 2_000_000;
struct EntryStream<'a> {
    seen: usize,
    skipped_dirs: usize,
    truncated: bool,
    visit: &'a mut dyn FnMut(&CrawledEntry) -> Result<(), String>,
}

impl EntryStream<'_> {
    fn ready(&mut self, state: &IndexingState) -> bool {
        if state.is_cancelled() || self.truncated {
            return false;
        }
        if self.seen >= MAX_STREAM_ENTRIES {
            self.truncated = true;
            return false;
        }
        true
    }
}

fn crawl_vfs_ewf(
    container_path: &str,
    state: &IndexingState,
    stream: &mut EntryStream,
) -> Result<(), String> {
    let vfs =
        crate::containers::open_cached_ewf_vfs(container_path, "/", "e01").map_err(
            |e| match e {
                crate::common::EvidenceSourceError::Container { message, .. } => message
                    .trim_start_matches("I/O error: ")
                    .trim_start_matches("Segment error: ")
                    .to_owned(),
                other => other.to_string(),
            },
        )?;

    crawl_vfs_recursive(vfs.as_ref(), container_path, "e01", "/", stream, 0, state)?;
    Ok(())
}

fn crawl_vfs_raw(
    container_path: &str,
    state: &IndexingState,
    stream: &mut EntryStream,
) -> Result<(), String> {
    let vfs = raw::vfs::RawVfs::open_with_physical_fallback(container_path)
        .map_err(|e| format!("Failed to open raw VFS: {:?}", e))?;

    crawl_vfs_recursive(&vfs, container_path, "raw", "/", stream, 0, state)?;
    Ok(())
}

// A directory and its NTFS 8.3 alias may appear in the same listing.
// Index both names, but visit the shared subtree once via the long name.
// Never infer identity from a tilde alone, or merge file hard links.
fn long_directory_inodes(
    listing: &[crate::common::vfs::DirEntry],
) -> std::collections::HashSet<u64> {
    let mut long_names = std::collections::HashSet::new();
    for item in listing {
        if item.is_directory && item.inode != 0 && !short_directory_name(&item.name) {
            long_names.insert(item.inode);
        }
    }
    long_names
}

fn short_directory_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    stem.len() <= 8
        && stem
            .rsplit_once('~')
            .is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn crawl_vfs_recursive<V: crate::common::vfs::VirtualFileSystem + ?Sized>(
    vfs: &V,
    container_path: &str,
    container_type: &str,
    dir_path: &str,
    stream: &mut EntryStream,
    depth: usize,
    state: &IndexingState,
) -> Result<(), String> {
    if depth > MAX_SEARCH_CRAWL_DEPTH {
        warn!(
            "Skipping search VFS crawl directory {}: maximum depth {} exceeded",
            dir_path, MAX_SEARCH_CRAWL_DEPTH
        );
        stream.skipped_dirs += 1;
        return Ok(());
    }
    let listing = match vfs.readdir(dir_path) {
        Ok(items) => items,
        Err(e) => {
            debug!("VFS readdir failed for {}: {:?}", dir_path, e);
            stream.skipped_dirs += 1;
            return Ok(());
        }
    };

    let long_names = long_directory_inodes(&listing);
    for item in &listing {
        if !stream.ready(state) {
            return Ok(());
        }
        let full_path = if dir_path == "/" {
            format!("/{}", item.name)
        } else {
            format!("{}/{}", dir_path, item.name)
        };

        // DirEntry only has name + is_directory; get size/modified from getattr
        let (file_size, modified_ts, empty_stream) = if !item.is_directory {
            match vfs.getattr(&full_path) {
                Ok(attr) => (
                    attr.size,
                    attr.modified
                        .map(|ns| ns / 1_000_000_000) // nanoseconds → seconds
                        .unwrap_or(0),
                    attr.size == 0,
                ),
                Err(_) => (0u64, 0i64, false),
            }
        } else {
            (0u64, 0i64, false)
        };

        let ext = Path::new(&item.name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let category = classify_extension(&ext);

        (stream.visit)(&CrawledEntry {
            data_addr: None,
            doc_id: format!("{}:{}", container_path, full_path),
            container_path: container_path.to_string(),
            container_type: container_type.to_string(),
            entry_path: full_path.clone(),
            filename: item.name.clone(),
            extension: ext.clone(),
            size: file_size,
            modified: modified_ts,
            is_dir: item.is_directory,
            category: category.to_string(),
            empty_stream,
            text_eligible: !item.is_directory && is_text_eligible(category),
        })?;
        stream.seen += 1;

        if item.is_directory
            && !(long_names.contains(&item.inode) && short_directory_name(&item.name))
        {
            crawl_vfs_recursive(
                vfs,
                container_path,
                container_type,
                &full_path,
                stream,
                depth + 1,
                state,
            )?;
        }
    }
    Ok(())
}

/// Crawl disk files (items directly on the filesystem, e.g., case documents).
fn crawl_disk_files(paths: &[String]) -> Result<Vec<CrawledEntry>, String> {
    let mut entries = Vec::new();
    for path in paths {
        crawl_disk_path(Path::new(path), &mut entries, 0)?;
    }
    Ok(entries)
}

// A traversal gap is a failed inventory, never a successful empty result.
fn crawl_disk_path(
    path: &Path,
    entries: &mut Vec<CrawledEntry>,
    depth: usize,
) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("Cannot inspect {}: {e}", path.display()))?;
    if meta.is_dir() {
        if depth > MAX_SEARCH_CRAWL_DEPTH {
            return Err(format!("Disk search depth exceeded at {}", path.display()));
        }
        for child in
            std::fs::read_dir(path).map_err(|e| format!("Cannot list {}: {e}", path.display()))?
        {
            let child = child.map_err(|e| format!("Cannot enumerate {}: {e}", path.display()))?;
            crawl_disk_path(&child.path(), entries, depth + 1)?;
        }
    } else if meta.is_file() {
        if entries.len() >= MAX_SEARCH_CRAWLED_ENTRIES {
            return Err(format!(
                "Disk search exceeds the {MAX_SEARCH_CRAWLED_ENTRIES} entry limit"
            ));
        }
        entries
            .push(make_disk_entry(path).ok_or_else(|| format!("Cannot index {}", path.display()))?);
    } else {
        return Err(format!(
            "Unsupported link or special file in search input: {}",
            path.display()
        ));
    }
    Ok(())
}

fn make_disk_entry(path: &Path) -> Option<CrawledEntry> {
    let filename = path.file_name()?.to_str()?.to_string();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let category = classify_extension(&ext);
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    Some(CrawledEntry {
        data_addr: None,
        doc_id: format!("disk:{}", path.display()),
        container_path: "disk".to_string(),
        container_type: "disk".to_string(),
        entry_path: path.to_string_lossy().to_string(),
        filename,
        extension: ext.clone(),
        size: meta.len(),
        modified,
        is_dir: false,
        category: category.to_string(),
        empty_stream: false,
        text_eligible: is_text_eligible(category),
    })
}

// =============================================================================
// Content Extraction — read text from files inside containers
// =============================================================================

/// Maximum content size to index per file (256 KB of text).
pub(super) const MAX_CONTENT_SIZE: usize = 256 * 1024;
/// Cap the text handed to Tantivy independently of bytes read through a
/// seekable parser. Keep the smaller default for the common short documents.
pub(super) const MAX_STREAM_TEXT_BYTES: usize = 2 * 1024 * 1024;
/// Enough input to fill the text budget even for UTF-16 ASCII with a BOM.
const MAX_TEXT_PREFIX_BYTES: u64 = (2 * MAX_CONTENT_SIZE + 2) as u64;
/// Maximum file size to read for expensive content extraction.
pub(super) const MAX_CONTENT_SOURCE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_INDEX_BINARY_ANALYSIS_BYTES: u64 = 32 * 1024 * 1024;
const MAX_INDEX_METADATA_LIST_ITEMS: usize = 32;
const MAX_INDEX_METADATA_VALUE_CHARS: usize = 180;
const MAX_SEARCH_CRAWL_DEPTH: usize = 128;
const MAX_SEARCH_CRAWLED_ENTRIES: usize = 250_000;

struct IndexedText {
    content: String,
    artifact: String,
    coverage: &'static str,
}

impl IndexedText {
    fn skipped(coverage: &'static str) -> Self {
        Self {
            content: String::new(),
            artifact: String::new(),
            coverage,
        }
    }
}

fn index_text(
    container_path: &str,
    entry: &CrawledEntry,
    enabled: bool,
    state: &IndexingState,
) -> IndexedText {
    if entry.is_dir {
        return IndexedText::skipped("directory");
    }
    if entry.empty_stream {
        return IndexedText::skipped("empty");
    }
    if !enabled {
        // A failed VFS getattr is different from a known zero-length file.
        // In content mode the live length lookup below retries the read.
        if entry.size == 0 && matches!(entry.container_type.as_str(), "e01" | "raw") {
            state.record_read_error(&entry.entry_path);
            return IndexedText::skipped("unreadable");
        }
        return IndexedText::skipped("metadata_only");
    }
    state.checkpoint_extract(entry, || extract_live(container_path, entry, state))
}

fn extract_live(container_path: &str, entry: &CrawledEntry, state: &IndexingState) -> IndexedText {
    let unreadable = |reason: String| {
        state.record_read_error(&entry.entry_path);
        debug!(
            "Search content unavailable for {}: {}",
            entry.entry_path, reason
        );
        IndexedText::skipped("unreadable")
    };
    let source = match open_entry_byte_source(container_path, entry) {
        Ok(s) => s,
        Err(e) => return unreadable(e),
    };
    let size = match checked_entry_length(source.as_ref(), entry.size) {
        Ok(n) => n,
        Err(e) => return unreadable(e),
    };
    if size == 0 {
        return IndexedText::skipped("empty");
    }
    let ext = entry.extension.as_str();
    let bounded = matches!(
        entry.container_type.as_str(),
        "disk" | "e01" | "raw" | "ad1"
    );
    let source = Arc::new(IndexSource {
        inner: source,
        cancel: state.cancel.clone(),
    });
    let mut input = IndexInput {
        source: source.as_ref(),
        size,
        prefix: Vec::new(),
    };
    let mut limit = MAX_CONTENT_SIZE;
    let decoded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        #[cfg(feature = "mod-viewers")]
        if matches!(ext, "pst" | "ost" | "msg" | "eml" | "mbox") {
            limit = MAX_STREAM_TEXT_BYTES;
            return super::mail_store::extract(source.clone(), size, ext).map(|(text, status)| {
                if text.is_empty() {
                    (text, status)
                } else {
                    (text, "mail")
                }
            });
        }
        if bounded
            && super::forensic::supports(&entry.filename, ext)
            && super::forensic::streamable(ext)
        {
            limit = MAX_STREAM_TEXT_BYTES;
            return super::forensic::extract_stream(source.clone(), size, ext);
        }
        if bounded && super::documents::streamable(ext, size) {
            limit = MAX_STREAM_TEXT_BYTES;
            return super::documents::extract(source.clone(), size, ext);
        }
        input.extract_entry_text(entry)
    }));
    if state.cancel.load(Ordering::Acquire) {
        // Interrupted reads are neither evidence damage nor saved outcomes.
        return IndexedText::skipped("unreadable");
    }
    let (text, mut status) = match decoded {
        Ok(Ok(result)) => result,
        Ok(Err(e)) => return unreadable(e),
        Err(_) => (String::new(), "failed"),
    };
    let mut artifact = match extract_index_artifact(&input) {
        Ok(a) => a,
        Err(e) => return unreadable(e),
    };
    enrich_index_binary_artifact_metadata(&input, &mut artifact, entry);
    // Keep derived metadata separate from text. A preview can duplicate or
    // exhaust the document text budget and generate misleading content hits.
    let metadata = truncate_index_content(artifact_search_terms(&artifact).join("\n"));
    if text.len() > limit && status == "extracted" {
        status = "partial";
    }
    let content = truncate_to(text, limit);
    if !content.is_empty() {
        state.content_extracted.fetch_add(1, Ordering::Relaxed);
    }
    IndexedText {
        content,
        artifact: metadata,
        coverage: status,
    }
}

/// The parsers can keep an owned reader. Check cancellation on each physical
/// request, even during a very large single entry.
struct IndexSource {
    inner: Box<dyn EvidenceByteSource>,
    cancel: Arc<AtomicBool>,
}

impl EvidenceByteSource for IndexSource {
    fn source_ref(&self) -> EvidenceSourceRef {
        self.inner.source_ref()
    }
    fn len(&self) -> EvidenceSourceResult<u64> {
        self.inner.len()
    }
    fn read_range(&self, offset: u64, size: usize) -> EvidenceSourceResult<Vec<u8>> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(crate::common::evidence_source::EvidenceSourceError::Io {
                source_id: self.source_ref().display_id(),
                message: "Indexing cancelled".into(),
            });
        }
        self.inner.read_range(offset, size)
    }
}

/// Reuse the bytes already read for text when extracting the artifact header.
/// In particular, each AD1 range read reopens the segments and chunk table.
struct IndexInput<'a> {
    source: &'a dyn EvidenceByteSource,
    size: u64,
    prefix: Vec<u8>,
}

impl EvidenceByteSource for IndexInput<'_> {
    fn source_ref(&self) -> EvidenceSourceRef {
        self.source.source_ref()
    }

    fn len(&self) -> EvidenceSourceResult<u64> {
        Ok(self.size)
    }

    fn read_range(&self, offset: u64, size: usize) -> EvidenceSourceResult<Vec<u8>> {
        if offset == 0 && size <= self.prefix.len() {
            return Ok(self.prefix[..size].to_vec());
        }
        self.source.read_range(offset, size)
    }
}

fn expanded_format(filename: &str, ext: &str) -> bool {
    super::forensic::supports(filename, ext)
        || super::extract::legacy_format(ext)
        || super::ocr::supports(ext)
        || matches!(
            ext,
            "pst" | "ost" | "msg" | "eml" | "mbox" | "docx" | "xlsx" | "pptx"
        )
}

impl IndexInput<'_> {
    fn extract_entry_text(
        &mut self,
        entry: &CrawledEntry,
    ) -> Result<(String, &'static str), String> {
        let ext = entry.extension.as_str();
        // On platforms without Vision there is no reason to load an entire
        // raster file. PDFs may still have an embedded text layer.
        #[cfg(not(all(target_os = "macos", core_macos_ocr)))]
        if ext != "pdf" && super::ocr::supports(ext) {
            return Ok((String::new(), "ocr_unavailable"));
        }
        let forensic = super::forensic::supports(&entry.filename, ext);
        let plain =
            !forensic && super::extract::is_plain_text(&entry.filename, ext, &entry.category);
        if !plain && !entry.text_eligible && ext != "zip" && !expanded_format(&entry.filename, ext)
        {
            return Ok((String::new(), "unsupported"));
        }
        // Some archive backends inflate the entire member even for a small read.
        let bounded = matches!(
            entry.container_type.as_str(),
            "disk" | "e01" | "raw" | "ad1"
        );
        if self.size > MAX_CONTENT_SOURCE_BYTES && !(plain && bounded) {
            return Ok((String::new(), "oversized"));
        }
        let read_size = if plain {
            self.size.min(MAX_TEXT_PREFIX_BYTES)
        } else {
            self.size
        };
        self.prefix =
            read_range_fully(self.source, 0, read_size as usize).map_err(|e| e.to_string())?;
        if forensic {
            return Ok(super::forensic::extract(&self.prefix, ext));
        }
        let category = if plain { "text" } else { &entry.category };
        let (text, mut status) = super::extract::extract(&self.prefix, &entry.extension, category);
        if read_size < self.size && matches!(status, "extracted" | "empty_text") {
            status = "partial";
        }
        Ok((text, status))
    }
}

#[cfg(test)]
fn extract_content_from_container(container_path: &str, entry: &CrawledEntry) -> String {
    let text = index_text(container_path, entry, true, &IndexingState::new());
    format!("{}\n{}", text.artifact, text.content)
}

fn extract_index_artifact(source: &dyn EvidenceByteSource) -> Result<NormalizedArtifact, String> {
    extract_normalized_artifact(
        source,
        ArtifactExtractionOptions {
            header_bytes: 4096,
            // Text is decoded separately. Request header-derived metadata only.
            preview_bytes: 0,
        },
    )
    .map_err(|e| e.to_string())
}

fn enrich_index_binary_artifact_metadata(
    source: &dyn EvidenceByteSource,
    artifact: &mut NormalizedArtifact,
    entry: &CrawledEntry,
) {
    if !is_index_binary_artifact(artifact, entry) {
        return;
    }

    let size = match source.len() {
        Ok(size) => size,
        Err(error) => {
            debug!(
                "Binary index size lookup failed for {}: {}",
                entry.entry_path, error
            );
            return;
        }
    };
    if size > MAX_INDEX_BINARY_ANALYSIS_BYTES {
        artifact.metadata.insert(
            "binary.indexAnalysisStatus".to_string(),
            "skipped-oversize".to_string(),
        );
        return;
    }
    let Ok(read_len) = usize::try_from(size) else {
        artifact.metadata.insert(
            "binary.indexAnalysisStatus".to_string(),
            "skipped-platform-size".to_string(),
        );
        return;
    };
    let data = match read_range_fully(source, 0, read_len) {
        Ok(data) => data,
        Err(error) => {
            debug!(
                "Binary index read failed for {}: {}",
                entry.entry_path, error
            );
            return;
        }
    };
    let info = match analyze_binary_bytes(source.source_ref().display_id(), &data) {
        Ok(info) => info,
        Err(error) => {
            debug!(
                "Binary index analysis failed for {}: {}",
                entry.entry_path, error
            );
            return;
        }
    };

    artifact
        .metadata
        .extend(index_binary_artifact_metadata_from_info(&info));
    if info.pe_is_driver {
        artifact.category = "system".to_string();
        artifact.type_description = info
            .pe_driver_type
            .as_ref()
            .map(|driver_type| format!("Windows {driver_type}"))
            .unwrap_or_else(|| "Windows Driver Artifact".to_string());
    }
}

fn is_index_binary_artifact(artifact: &NormalizedArtifact, entry: &CrawledEntry) -> bool {
    artifact.category == "executable"
        || artifact
            .mime_type
            .as_deref()
            .is_some_and(|mime| mime.contains("executable") || mime.contains("mach-binary"))
        || is_index_binary_extension(artifact.extension.as_deref())
        || is_index_binary_extension(Some(entry.extension.as_str()))
}

fn is_index_binary_extension(extension: Option<&str>) -> bool {
    let Some(extension) = extension else {
        return false;
    };
    [
        "sys", "drv", "ko", "exe", "dll", "ocx", "efi", "elf", "so", "dylib", "kext",
    ]
    .iter()
    .any(|candidate| extension.eq_ignore_ascii_case(candidate))
}

fn index_binary_artifact_metadata_from_info(info: &BinaryInfo) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    metadata.insert(
        "binary.indexAnalysisStatus".to_string(),
        "parsed".to_string(),
    );
    metadata.insert(
        "binary.format".to_string(),
        index_binary_format_name(&info.format).to_string(),
    );
    metadata.insert("binary.architecture".to_string(), info.architecture.clone());
    metadata.insert("binary.is64Bit".to_string(), info.is_64bit.to_string());
    metadata.insert("binary.fileSize".to_string(), info.file_size.to_string());
    metadata.insert(
        "binary.importLibraryCount".to_string(),
        info.imports.len().to_string(),
    );
    metadata.insert(
        "binary.exportCount".to_string(),
        info.exports.len().to_string(),
    );
    metadata.insert(
        "binary.sectionCount".to_string(),
        info.sections.len().to_string(),
    );
    metadata.insert(
        "binary.stringCount".to_string(),
        info.strings.len().to_string(),
    );
    if let Some(entry_point) = info.entry_point {
        metadata.insert(
            "binary.entryPoint".to_string(),
            format!("0x{entry_point:x}"),
        );
    }
    if !info.imports.is_empty() {
        let libraries = info
            .imports
            .iter()
            .take(32)
            .map(|import| import.library.clone())
            .collect::<Vec<_>>();
        insert_index_joined_metadata(&mut metadata, "binary.importLibraries", &libraries);
    }
    if !info.exports.is_empty() {
        let exports = info
            .exports
            .iter()
            .take(32)
            .map(|export| export.name.clone())
            .collect::<Vec<_>>();
        insert_index_joined_metadata(&mut metadata, "binary.exports", &exports);
    }
    if !info.sections.is_empty() {
        let sections = info
            .sections
            .iter()
            .take(32)
            .map(|section| section.name.clone())
            .collect::<Vec<_>>();
        insert_index_joined_metadata(&mut metadata, "binary.sections", &sections);
    }
    if let Some(timestamp) = info.pe_timestamp {
        metadata.insert("pe.timestamp".to_string(), timestamp.to_string());
    }
    if let Some(checksum) = info.pe_checksum {
        metadata.insert("pe.checksum".to_string(), format!("0x{checksum:08x}"));
    }
    if let Some(subsystem) = &info.pe_subsystem {
        metadata.insert("pe.subsystem".to_string(), subsystem.clone());
    }
    if let Some(version) = &info.pe_linker_version {
        metadata.insert("pe.linkerVersion".to_string(), version.clone());
    }
    if let Some(version) = &info.pe_os_version {
        metadata.insert("pe.osVersion".to_string(), version.clone());
    }
    if let Some(version) = &info.pe_image_version {
        metadata.insert("pe.imageVersion".to_string(), version.clone());
    }
    if let Some(version) = &info.pe_subsystem_version {
        metadata.insert("pe.subsystemVersion".to_string(), version.clone());
    }
    if let Some(image_base) = info.pe_image_base {
        metadata.insert("pe.imageBase".to_string(), format!("0x{image_base:x}"));
    }
    if let Some(section_alignment) = info.pe_section_alignment {
        metadata.insert(
            "pe.sectionAlignment".to_string(),
            section_alignment.to_string(),
        );
    }
    if let Some(file_alignment) = info.pe_file_alignment {
        metadata.insert("pe.fileAlignment".to_string(), file_alignment.to_string());
    }
    if let Some(size_of_image) = info.pe_size_of_image {
        metadata.insert("pe.sizeOfImage".to_string(), size_of_image.to_string());
    }
    if let Some(size_of_headers) = info.pe_size_of_headers {
        metadata.insert("pe.sizeOfHeaders".to_string(), size_of_headers.to_string());
    }
    if let Some(characteristics) = &info.pe_dll_characteristics {
        metadata.insert("pe.dllCharacteristics".to_string(), characteristics.clone());
    }
    insert_index_joined_metadata(
        &mut metadata,
        "pe.dllCharacteristicsDetail",
        &info.pe_dll_characteristics_detail,
    );
    if let Some(size) = info.pe_certificate_table_size {
        metadata.insert("pe.certificateTableSize".to_string(), size.to_string());
    }
    metadata.insert("pe.isDriver".to_string(), info.pe_is_driver.to_string());
    if let Some(driver_type) = &info.pe_driver_type {
        metadata.insert("pe.driverType".to_string(), driver_type.clone());
    }
    insert_index_joined_metadata(
        &mut metadata,
        "pe.driverIndicators",
        &info.pe_driver_indicators,
    );
    for (key, value) in &info.pe_version_info {
        metadata.insert(format!("pe.version.{key}"), value.clone());
    }
    if info.pe_is_driver {
        insert_index_pe_driver_string_metadata(&mut metadata, &info.strings);
    }
    if let Some(module) = info
        .linux_module_info
        .as_ref()
        .filter(|module| module.detected)
    {
        insert_index_linux_module_metadata(&mut metadata, module);
    }
    metadata
}

fn insert_index_linux_module_metadata(
    metadata: &mut BTreeMap<String, String>,
    module: &LinuxModuleInfo,
) {
    metadata.insert("linux.moduleDetected".to_string(), "true".to_string());
    insert_index_joined_metadata(metadata, "linux.moduleNames", &module.names);
    insert_index_joined_metadata(metadata, "linux.moduleVersions", &module.versions);
    insert_index_joined_metadata(metadata, "linux.moduleVermagic", &module.vermagic);
    insert_index_joined_metadata(metadata, "linux.moduleLicenses", &module.licenses);
    insert_index_joined_metadata(metadata, "linux.moduleAuthors", &module.authors);
    insert_index_joined_metadata(metadata, "linux.moduleDescriptions", &module.descriptions);
    insert_index_joined_metadata(metadata, "linux.moduleAliases", &module.aliases);
    insert_index_joined_metadata(metadata, "linux.moduleDependencies", &module.dependencies);
    insert_index_joined_metadata(metadata, "linux.moduleFirmware", &module.firmware);
    insert_index_joined_metadata(metadata, "linux.moduleSigners", &module.signers);
    insert_index_joined_metadata(metadata, "linux.moduleSignatures", &module.signatures);
}

fn insert_index_pe_driver_string_metadata(
    metadata: &mut BTreeMap<String, String>,
    strings: &[String],
) {
    let mut service_names = Vec::new();
    let mut device_names = Vec::new();
    let mut dos_device_names = Vec::new();
    let mut registry_paths = Vec::new();
    let mut pdb_paths = Vec::new();
    let mut urls = Vec::new();
    let mut guids = Vec::new();
    let mut indexed_strings = Vec::new();

    for value in strings {
        push_index_unique_limited(
            &mut indexed_strings,
            truncate_index_metadata_value(value, MAX_INDEX_METADATA_VALUE_CHARS),
        );
        if let Some(service_name) = extract_index_windows_driver_service_name(value) {
            push_index_unique_limited(&mut service_names, service_name);
        }
        if let Some(device_name) = extract_index_windows_object_name(value, "\\device\\") {
            push_index_unique_limited(&mut device_names, device_name);
        }
        if let Some(dos_device_name) = extract_index_windows_object_name(value, "\\dosdevices\\") {
            push_index_unique_limited(&mut dos_device_names, dos_device_name);
        }
        if let Some(registry_path) = extract_index_windows_driver_registry_path(value) {
            push_index_unique_limited(&mut registry_paths, registry_path);
        }
        if let Some(pdb_path) = extract_index_windows_driver_pdb_path(value) {
            push_index_unique_limited(&mut pdb_paths, pdb_path);
        }
        if let Some(url) = extract_index_embedded_url(value) {
            push_index_unique_limited(&mut urls, url);
        }
        if let Some(guid) = extract_index_braced_guid(value) {
            push_index_unique_limited(&mut guids, guid);
        }
    }

    insert_index_joined_metadata(metadata, "binary.strings", &indexed_strings);
    insert_index_joined_metadata(metadata, "pe.driverServiceNames", &service_names);
    insert_index_joined_metadata(metadata, "pe.driverDeviceNames", &device_names);
    insert_index_joined_metadata(metadata, "pe.driverDosDeviceNames", &dos_device_names);
    insert_index_joined_metadata(metadata, "pe.driverRegistryPaths", &registry_paths);
    insert_index_joined_metadata(metadata, "pe.driverPdbPaths", &pdb_paths);
    insert_index_joined_metadata(metadata, "pe.driverUrls", &urls);
    insert_index_joined_metadata(metadata, "pe.driverGuids", &guids);
}

fn extract_index_windows_driver_service_name(value: &str) -> Option<String> {
    let normalized = value.replace('/', "\\");
    for marker in [
        "\\currentcontrolset\\services\\",
        "\\controlset001\\services\\",
        "\\controlset002\\services\\",
        "\\controlset003\\services\\",
    ] {
        if let Some(name) = extract_index_after_marker(&normalized, marker) {
            return Some(name);
        }
    }
    None
}

fn extract_index_windows_object_name(value: &str, marker: &str) -> Option<String> {
    let normalized = value.replace('/', "\\");
    extract_index_after_marker(&normalized, marker)
}

fn extract_index_after_marker(value: &str, marker: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let start = lower.find(marker)?.checked_add(marker.len())?;
    let rest = value.get(start..)?;
    let end = rest
        .find(|ch: char| ch == '\\' || ch == '/' || ch.is_whitespace() || ch == '\0')
        .unwrap_or(rest.len());
    let candidate = rest.get(..end)?.trim_matches(['"', '\'']);
    (!candidate.is_empty()).then(|| truncate_index_metadata_value(candidate, 120))
}

fn extract_index_windows_driver_registry_path(value: &str) -> Option<String> {
    extract_index_segment_starting_with(value, "\\registry\\machine\\")
        .or_else(|| {
            extract_index_segment_starting_with(value, "system\\currentcontrolset\\services\\")
        })
        .or_else(|| extract_index_segment_starting_with(value, "system\\controlset001\\services\\"))
        .map(|value| value.replace('/', "\\"))
}

fn extract_index_segment_starting_with(value: &str, marker: &str) -> Option<String> {
    let normalized = value.replace('/', "\\");
    let lower = normalized.to_ascii_lowercase();
    let start = lower.find(marker)?;
    let rest = normalized.get(start..)?;
    let end = rest
        .find(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '\'' | ',' | ';' | ')' | ']'))
        .unwrap_or(rest.len());
    let candidate = rest
        .get(..end)?
        .trim_matches(['\0', '"', '\'', ':', '.', '\\']);
    (!candidate.is_empty()).then(|| truncate_index_metadata_value(candidate, 180))
}

fn extract_index_windows_driver_pdb_path(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let end = lower.find(".pdb")?.checked_add(4)?;
    let prefix = value.get(..end)?;
    let start = prefix
        .rfind(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '\''))
        .map(|index| index + 1)
        .unwrap_or(0);
    let candidate = prefix.get(start..)?.trim_matches(['\0', '"', '\'']);
    if candidate.len() < 5 || !(candidate.contains('\\') || candidate.contains('/')) {
        return None;
    }
    Some(truncate_index_metadata_value(candidate, 180))
}

fn extract_index_embedded_url(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let start = lower.find("https://").or_else(|| lower.find("http://"))?;
    let raw = value.get(start..)?;
    let end = raw
        .find(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | ')' | ']'))
        .unwrap_or(raw.len());
    let candidate = raw.get(..end)?.trim_end_matches(['.', ',', ';']);
    Some(truncate_index_metadata_value(candidate, 180)).filter(|value| value.contains("://"))
}

fn extract_index_braced_guid(value: &str) -> Option<String> {
    let start = value.find('{')?;
    let end = value.get(start..)?.find('}')?.checked_add(start + 1)?;
    let candidate = value.get(start..end)?;
    is_index_braced_guid(candidate).then(|| candidate.to_ascii_uppercase())
}

fn is_index_braced_guid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 38 || bytes.first() != Some(&b'{') || bytes.last() != Some(&b'}') {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate().skip(1).take(36) {
        match index {
            9 | 14 | 19 | 24 => {
                if *byte != b'-' {
                    return false;
                }
            }
            _ => {
                if !byte.is_ascii_hexdigit() {
                    return false;
                }
            }
        }
    }
    true
}

fn push_index_unique_limited(values: &mut Vec<String>, value: String) {
    if values.len() >= MAX_INDEX_METADATA_LIST_ITEMS || value.is_empty() {
        return;
    }
    if !values.iter().any(|existing| existing == &value) {
        values.push(value);
    }
}

fn truncate_index_metadata_value(value: &str, max_chars: usize) -> String {
    let value = value.trim();
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    value.chars().take(max_chars).collect()
}

fn index_binary_format_name(format: &BinaryFormat) -> &'static str {
    match format {
        BinaryFormat::PE32 => "PE32",
        BinaryFormat::PE64 => "PE64",
        BinaryFormat::ELF32 => "ELF32",
        BinaryFormat::ELF64 => "ELF64",
        BinaryFormat::MachO32 => "Mach-O 32",
        BinaryFormat::MachO64 => "Mach-O 64",
        BinaryFormat::MachOFat => "Universal Binary",
        BinaryFormat::Unknown => "Unknown",
    }
}

fn insert_index_joined_metadata(
    metadata: &mut BTreeMap<String, String>,
    key: &str,
    values: &[String],
) {
    if !values.is_empty() {
        metadata.insert(key.to_string(), values.join("; "));
    }
}

fn artifact_search_terms(artifact: &NormalizedArtifact) -> Vec<String> {
    let mut terms = vec![
        artifact.name.clone(),
        artifact.type_description.clone(),
        artifact.category.clone(),
        artifact.confidence.clone(),
    ];

    if let Some(extension) = &artifact.extension {
        terms.push(extension.clone());
    }
    if let Some(mime_type) = &artifact.mime_type {
        terms.push(mime_type.clone());
    }

    for (key, value) in &artifact.metadata {
        if key.starts_with("preview.") {
            continue;
        }
        terms.push(key.clone());
        if !value.is_empty() {
            terms.push(value.clone());
            terms.push(format!("{key}:{value}"));
        }
    }

    terms
        .into_iter()
        .map(|term| term.trim().to_string())
        .filter(|term| !term.is_empty())
        .collect()
}

fn truncate_index_content(text: String) -> String {
    truncate_to(text, MAX_CONTENT_SIZE)
}

fn truncate_to(text: String, limit: usize) -> String {
    if text.len() <= limit {
        return text;
    }

    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

/// Open a byte source for a crawled entry.
/// Use the same bounded reader and exact AD1 address as the search pipeline.
pub(crate) fn examination_source(
    container_path: &str,
    entry_path: &str,
    data_addr: Option<u64>,
    size: u64,
) -> Result<std::sync::Arc<dyn EvidenceByteSource>, String> {
    if entry_path.is_empty()
        || entry_path.contains('\0')
        || entry_path.split(['/', '\\']).any(|part| part == "..")
    {
        return Err("Select a valid file within the evidence image.".into());
    }
    let kind = if ad1::is_ad1(container_path).unwrap_or(false) {
        "ad1"
    } else if ewf::is_l01_file(container_path).unwrap_or(false) {
        "l01"
    } else if ewf::is_ewf(container_path).unwrap_or(false) {
        "e01"
    } else if raw::is_raw(container_path).unwrap_or(false) {
        "raw"
    } else if archive::is_archive(container_path).unwrap_or(false) {
        "archive"
    } else {
        return Err("This evidence format does not support examination.".into());
    };
    let source = open_container_entry_source_with_options(
        container_path,
        entry_path,
        kind,
        ContainerEntrySourceOptions {
            known_size: size_hint(size),
            data_addr: if kind == "ad1" { data_addr } else { None },
        },
    )
    .map_err(|e| format!("Cannot open evidence entry: {e}"))?;
    checked_entry_length(source.as_ref(), size)?;
    Ok(std::sync::Arc::from(source))
}

fn open_entry_byte_source(
    container_path: &str,
    entry: &CrawledEntry,
) -> Result<Box<dyn EvidenceByteSource>, String> {
    match entry.container_type.as_str() {
        "disk" => Ok(Box::new(LocalFileByteSource::new(&entry.entry_path))),
        container_type => open_container_entry_source_with_options(
            container_path,
            &entry.entry_path,
            container_type,
            ContainerEntrySourceOptions {
                known_size: size_hint(entry.size),
                data_addr: entry.data_addr,
            },
        )
        .map_err(|e| format!("Container entry source: {}", e)),
    }
}

fn size_hint(size: u64) -> Option<u64> {
    if size > 0 {
        Some(size)
    } else {
        None
    }
}

fn add_indexed_count(total: u64, count: u64) -> u64 {
    total.saturating_add(count)
}

fn checked_entry_length(source: &dyn EvidenceByteSource, expected: u64) -> Result<u64, String> {
    let size = source.len().map_err(|e| e.to_string())?;
    if expected != 0 && expected != size {
        return Err("Entry length changed during indexing".into());
    }
    Ok(size)
}

fn parse_timestamp(ts: &str) -> i64 {
    if ts.is_empty() {
        return 0;
    }
    // Try common formats: ISO 8601, "YYYY-MM-DD HH:MM:SS", epoch seconds
    if let Ok(epoch) = ts.parse::<i64>() {
        return epoch;
    }
    // Simple ISO 8601 parse (YYYY-MM-DDTHH:MM:SS)
    // This is a best-effort parse; we don't need precision for search faceting
    0
}

fn parse_timestamp_opt(ts: Option<&str>) -> i64 {
    ts.map(parse_timestamp).unwrap_or(0)
}

// =============================================================================
// Main Indexing Functions
// =============================================================================

/// Index a single container into the search index.
///
/// This is the main indexing function. It:
/// 1. Crawls the container to enumerate all files
/// 2. Indexes metadata (filename, extension, size, category)
/// 3. Optionally extracts and indexes text content
///
/// Returns the number of files indexed.
pub fn index_container(
    search_index: &SearchIndex,
    container_path: &str,
    index_content: bool,
    state: &IndexingState,
) -> Result<u64, String> {
    let count = append_container(search_index, container_path, index_content, state)?;
    search_index.commit()?;
    Ok(count)
}

fn append_container(
    search_index: &SearchIndex,
    container_path: &str,
    index_content: bool,
    state: &IndexingState,
) -> Result<u64, String> {
    if state.is_cancelled() {
        return Ok(0);
    }

    info!(
        "Indexing container: {} (content={})",
        container_path, index_content
    );

    crate::containers::invalidate_byte_sources_under(Path::new(container_path));
    // Determine container type and crawl
    let is_ewf = ewf::is_ewf(container_path).unwrap_or(false);
    let is_l01 = ewf::is_l01_file(container_path).unwrap_or(false);
    let is_raw = raw::is_raw(container_path).unwrap_or(false);
    let is_ad1 = ad1::is_ad1(container_path).unwrap_or(false);
    let is_archive = archive::is_archive(container_path).unwrap_or(false);

    let streaming = is_ad1 || ((is_ewf || is_raw) && !(is_l01 || is_archive));
    let mut indexed = 0u64;
    let mut write = |entry: &CrawledEntry, text: IndexedText| -> Result<(), String> {
        // Add document to index
        search_index
            .add_with_coverage(
                &entry.doc_id,
                &entry.container_path,
                &entry.container_type,
                &entry.entry_path,
                &entry.filename,
                &entry.extension,
                &text.content,
                entry.size,
                entry.modified,
                entry.is_dir,
                &entry.category,
                text.coverage,
                &text.artifact,
            )
            .map_err(|e| format!("Failed to index {}: {}", entry.entry_path, e))?;

        indexed += 1;
        state.files_indexed.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };
    if streaming {
        // Parse bounded batches of disk-image entries on a small private pool.
        // Keep traversal, updates and writes ordered. In particular, do not
        // retain an entire image's paths or queue unbounded decoded data.
        use rayon::prelude::*;
        let pool = (index_content && !is_ad1)
            .then(|| {
                rayon::ThreadPoolBuilder::new()
                    .num_threads(std::thread::available_parallelism().map_or(2, |n| n.get().min(4)))
                    .stack_size(8 * 1024 * 1024)
                    .build()
                    .ok()
            })
            .flatten();
        let mut batch = Vec::with_capacity(32);
        let flush = |batch: &mut Vec<CrawledEntry>,
                     write: &mut dyn FnMut(&CrawledEntry, IndexedText) -> Result<(), String>|
         -> Result<(), String> {
            if let Some(pool) = &pool {
                let results: Vec<_> = pool.install(|| {
                    batch
                        .par_iter()
                        .map(|entry| {
                            (!state.is_cancelled())
                                .then(|| index_text(container_path, entry, true, state))
                        })
                        .collect()
                });
                for (entry, text) in batch.drain(..).zip(results) {
                    if let Some(text) = text {
                        write(&entry, text)?;
                    }
                }
            }
            Ok(())
        };
        let mut last_progress = std::time::Instant::now();
        state.stream_progress(container_path, index_content, "");
        let mut visit = |entry: &CrawledEntry| -> Result<(), String> {
            state.files_total.fetch_add(1, Ordering::Relaxed);
            if pool.is_some() {
                batch.push(entry.clone());
                if batch.len() == 32 {
                    flush(&mut batch, &mut write)?;
                }
            } else {
                write(
                    entry,
                    index_text(container_path, entry, index_content, state),
                )?;
            }
            if last_progress.elapsed().as_millis() >= 400 {
                state.stream_progress(container_path, index_content, &entry.filename);
                last_progress = std::time::Instant::now();
            }
            Ok(())
        };
        let mut stream = EntryStream {
            seen: 0,
            skipped_dirs: 0,
            truncated: false,
            visit: &mut visit,
        };
        let traversal = if is_ad1 {
            let root = ad1::get_root_children_v2(container_path).map_err(|e| e.to_string())?;
            crawl_ad1_recursive(container_path, &root, &mut stream, state, 0)
        } else if is_ewf {
            crawl_vfs_ewf(container_path, state, &mut stream)
        } else {
            crawl_vfs_raw(container_path, state, &mut stream)
        };
        let (truncated, skipped_dirs) = (stream.truncated, stream.skipped_dirs);
        flush(&mut batch, &mut write)?;
        traversal?;
        if truncated {
            return Err(format!(
                "reached the {MAX_STREAM_ENTRIES} entry limit. Results may be incomplete."
            ));
        }
        if skipped_dirs > 0 {
            return Err(format!("{} directories could not be scanned", skipped_dirs));
        }
    } else {
        let entries = if is_l01 {
            crawl_l01(container_path)?
        } else if is_archive {
            crawl_archive(container_path)?
        } else {
            return Err("Unsupported container type".into());
        };
        state
            .files_total
            .fetch_add(entries.len() as u64, Ordering::Relaxed);
        for (i, entry) in entries.iter().enumerate() {
            if state.is_cancelled() {
                break;
            }
            if i.is_multiple_of(1000) {
                if let Some(emit) = &state.emit {
                    let phase = if index_content {
                        IndexPhase::ExtractingContent
                    } else {
                        IndexPhase::IndexingMetadata
                    };
                    emit(state.progress(container_path, phase, &entry.filename));
                }
            }
            write(
                entry,
                index_text(container_path, entry, index_content, state),
            )?;
        }
    }

    info!(
        "Indexed {} files from {} ({} with content)",
        indexed,
        container_path,
        state.content_extracted.load(Ordering::Relaxed)
    );

    Ok(indexed)
}

/// Index disk files (e.g., case documents found on the filesystem).
pub fn index_disk_files(
    search_index: &SearchIndex,
    paths: &[String],
    index_content: bool,
    state: &IndexingState,
) -> Result<u64, String> {
    let entries = crawl_disk_files(paths)?;
    state
        .files_total
        .fetch_add(entries.len() as u64, Ordering::Relaxed);

    let mut indexed = 0u64;
    for entry in &entries {
        if state.is_cancelled() {
            break;
        }

        let text = index_text("disk", entry, index_content, state);
        search_index
            .add_with_coverage(
                &entry.doc_id,
                &entry.container_path,
                &entry.container_type,
                &entry.entry_path,
                &entry.filename,
                &entry.extension,
                &text.content,
                entry.size,
                entry.modified,
                entry.is_dir,
                &entry.category,
                text.coverage,
                &text.artifact,
            )
            .map_err(|e| format!("Failed to index disk file {}: {e}", entry.entry_path))?;
        indexed += 1;
        state.files_indexed.fetch_add(1, Ordering::Relaxed);
    }

    search_index.commit()?;
    Ok(indexed)
}

/// Continue with readable evidence after a gap. A failed container must not
/// retain its old results or prevent later containers from being indexed.
pub(crate) fn index_with_issues(
    index: &SearchIndex,
    path: &str,
    content: bool,
    state: &IndexingState,
    issues: &mut Vec<String>,
    read_warnings: &mut Vec<String>,
) -> u64 {
    let name = Path::new(path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let mut incomplete = false;
    if ad1::is_ad1(path).unwrap_or(false) {
        if let Ok(status) = ad1::get_container_status_v2(path) {
            if !status.is_complete {
                incomplete = true;
                issues.push(format!("{name} — {}", status.status_message));
            }
        }
    }
    let before = state.content_errors.load(Ordering::Relaxed);
    let count = match append_container(index, path, content, state) {
        Ok(count) => count,
        Err(e) => {
            if !incomplete {
                issues.push(format!("{name} — {e}"));
            }
            0
        }
    };
    let errors = state.content_errors.load(Ordering::Relaxed) - before;
    if errors > 0 {
        read_warnings.push(format!("{name} — {}", state.take_read_warning(errors)));
    }
    count
}

fn rollback_staged(index: &SearchIndex) -> Result<(), String> {
    let mut guard = index
        .writer
        .lock()
        .map_err(|e| format!("Writer lock: {e}"))?;
    if let Some(writer) = guard.as_mut() {
        writer
            .rollback()
            .map_err(|e| format!("Could not restore the previous search index: {e}"))?;
    }
    Ok(())
}

/// Re-index everything: delete all documents and re-crawl all containers.
pub fn rebuild_index(
    search_index: &SearchIndex,
    container_paths: &[String],
    index_content: bool,
    state: &IndexingState,
) -> Result<u64, String> {
    let stamp = super::inventory::inventory(container_paths, index_content);
    if state.is_cancelled() {
        return Err("Indexing cancelled".into());
    }
    let session = checkpoint::Session::start(
        search_index,
        state,
        stamp.as_deref().filter(|_| index_content),
    );
    // Keep the previous commit available during a long content upgrade.
    // Only do this when all parts still match a completed image inventory.
    // Changed sources must lose stale hits immediately.
    let keep_previous = stamp.as_deref().is_some_and(|current| {
        search_index.can_stage_previous(current)
            || (index_content
                && super::inventory::inventory(container_paths, false)
                    .is_some_and(|catalog| search_index.can_stage_previous(&catalog)))
    });
    {
        let mut writer_guard = search_index
            .writer
            .lock()
            .map_err(|e| format!("Writer lock: {}", e))?;
        writer_guard
            .as_mut()
            .ok_or("Index writer has been closed")?
            .delete_all_documents()
            .map_err(|e| format!("Failed to clear index: {}", e))?;
    }
    if !keep_previous {
        search_index.commit()?;
    }
    let mut issues = Vec::new();
    let mut read_warnings = Vec::new();
    let mut total = 0u64;
    for path in container_paths {
        if state.is_cancelled() {
            break;
        }
        total = add_indexed_count(
            total,
            index_with_issues(
                search_index,
                path,
                index_content,
                state,
                &mut issues,
                &mut read_warnings,
            ),
        );
    }

    if state.is_cancelled() {
        rollback_staged(search_index)?;
        return Err("Indexing cancelled".into());
    }
    if keep_previous && !issues.is_empty() {
        // A traversal gap must not replace a complete catalog of these parts.
        rollback_staged(search_index)?;
        issues.extend(read_warnings);
        return Err(format!(
            "Partial index. Previous search index retained. {}",
            issues.join(" · ")
        ));
    }
    if let Some(emit) = &state.emit {
        emit(state.progress("Evidence", IndexPhase::Committing, ""));
    }
    // Publish the entire crawl once. No container's new results may become
    // visible before every input segment has passed its final check.
    if let Err(error) = search_index.finish_inventory(
        stamp.as_deref(),
        container_paths,
        index_content,
        issues.is_empty(),
        state,
    ) {
        rollback_staged(search_index).map_err(|reason| format!("{error}. {reason}"))?;
        return Err(error);
    }
    if issues.is_empty() {
        session.published();
    }
    issues.extend(read_warnings);
    if !issues.is_empty() {
        return Err(format!("Partial index. {}", issues.join(" · ")));
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::EvidenceSourceError;
    use std::io::{Cursor, Write};

    #[test]
    fn indexing_progress_is_bound_to_the_live_job() {
        let closed = Arc::new(AtomicBool::new(false));
        let (sender, events) = std::sync::mpsc::channel();
        let state =
            IndexingState::with_job_progress(closed.clone(), Some("job-a".into()), move |event| {
                sender.send(serde_json::to_value(event).unwrap()).unwrap();
            });
        state.report_progress("", IndexPhase::Scanning, "");
        state.stream_progress("shared.E01", true, "first.txt");
        state.report_progress("Evidence", IndexPhase::Committing, "");
        state.report_progress("", IndexPhase::Done, "");
        closed.store(true, Ordering::Release);
        state.stream_progress("shared.E01", true, "late.txt");
        state.report_progress("", IndexPhase::Done, "");
        let progress: Vec<_> = events.try_iter().collect();
        assert_eq!(progress.len(), 4);
        assert!(progress.iter().all(|p| p["progressId"] == "job-a"));
        assert_eq!(progress[1]["currentFile"], "first.txt");
        assert_eq!(progress[3]["percent"], 100.0);
    }

    #[test]
    fn fresh_rebuild_hides_all_hits_until_final_segment_validation() {
        let dir = tempfile::tempdir().unwrap();
        let index =
            std::sync::Arc::new(SearchIndex::open_or_create(&dir.path().join("idx")).unwrap());
        let part = dir.path().join("source.E01");
        // Segment discovery uses the filename. The signature-based archive
        // reader gives us a one-entry crawl without a disk image fixture.
        std::fs::write(&part, build_docx_with_document_xml(b"sample")).unwrap();
        let paths = vec![part.to_str().unwrap().to_owned()];
        let reader = index.clone();
        let state = IndexingState::with_progress(move |event| {
            if matches!(event.phase, IndexPhase::Committing) {
                assert_eq!(event.files_indexed, 1);
                assert_eq!(reader.searcher().num_docs(), 0);
                std::fs::write(&part, b"changed").unwrap();
            }
        });
        let err = rebuild_index(&index, &paths, false, &state).unwrap_err();
        assert!(err.contains("Evidence changed"), "{err}");
        index.commit().unwrap(); // A future write must not leak pending hits.
        assert_eq!(index.searcher().num_docs(), 0);
    }

    #[test]
    fn traversal_gap_preserves_the_previous_complete_catalog() {
        let dir = tempfile::tempdir().unwrap();
        let index = SearchIndex::open_or_create(&dir.path().join("idx")).unwrap();
        let part = dir.path().join("source.E01");
        std::fs::write(&part, b"damaged").unwrap();
        let paths = vec![part.to_str().unwrap().to_owned()];
        let old = crate::search::inventory::inventory(&paths, false).unwrap();
        index
            .add_document(
                "doc", &paths[0], "e01", "/note", "note", "", "", 1, 0, false, "text",
            )
            .unwrap();
        index.commit_with_inventory(Some(&old)).unwrap();
        let err = rebuild_index(&index, &paths, true, &IndexingState::new()).unwrap_err();
        assert!(err.contains("Previous search index retained"), "{err}");
        assert!(index.matches_inventory(&old));
        index.commit().unwrap();
        assert_eq!(index.searcher().num_docs(), 1);
    }

    #[test]
    fn image_progress_accumulates_across_sources_without_guessing_a_total() {
        let state = IndexingState::with_progress(|event| {
            assert_eq!(event.container_path, "second.E01");
            assert!(matches!(event.phase, IndexPhase::ExtractingContent));
            assert_eq!(event.files_indexed, 134);
            assert_eq!(event.content_extracted, 11);
            assert_eq!(event.files_total, 0);
            assert_eq!(event.percent, 0.0);
        });
        state.files_indexed.store(134, Ordering::Relaxed);
        state.files_total.store(134, Ordering::Relaxed);
        state.content_extracted.store(11, Ordering::Relaxed);
        state.stream_progress("second.E01", true, "current.txt");
    }

    #[test]
    fn content_warnings_are_bounded_and_scoped_to_one_container() {
        let state = IndexingState::new();
        state.record_read_error(&format!("{}/bad.txt", "文".repeat(170)));
        state.record_read_error("two\nlines");
        state.record_read_error("third");
        state.record_read_error("fourth");
        let warning = state.take_read_warning(4);
        assert!(warning.contains("4 entries"));
        assert!(warning.contains("/bad.txt, two lines, third"));
        assert!(warning.ends_with("and 1 more"));
        assert_eq!(warning.matches('文').count(), 152);
        state.record_read_error("next.ini");
        assert_eq!(
            state.take_read_warning(1),
            "could not read content for 1 entry (next.ini)"
        );
    }

    #[test]
    fn ad1_same_path_records_have_distinct_search_ids() {
        let items = [4989440, 40778583].map(|addr| ad1::TreeEntry {
            path: "Apps/package.appx".into(),
            item_addr: Some(addr),
            ..Default::default()
        });
        let mut ids = Vec::new();
        let mut stream = EntryStream {
            seen: 0,
            skipped_dirs: 0,
            truncated: false,
            visit: &mut |entry| {
                ids.push(entry.doc_id.clone());
                Ok(())
            },
        };
        crawl_ad1_recursive("image.ad1", &items, &mut stream, &IndexingState::new(), 0).unwrap();
        assert_eq!(
            ids,
            [
                "ad1-item:4989440:0:0:image.ad1",
                "ad1-item:40778583:0:0:image.ad1"
            ]
        );
    }

    #[test]
    fn stream_crosses_old_ceiling_and_only_warns_on_an_extra_entry() {
        let state = IndexingState::new();
        let mut stream = EntryStream {
            seen: MAX_SEARCH_CRAWLED_ENTRIES,
            skipped_dirs: 0,
            truncated: false,
            visit: &mut |_| Ok(()),
        };
        let file = ad1::TreeEntry {
            name: "note.txt".into(),
            item_addr: Some(121),
            ..Default::default()
        };
        let items = std::slice::from_ref(&file);
        crawl_ad1_recursive("image.ad1", items, &mut stream, &state, 0).unwrap();
        assert_eq!(stream.seen, MAX_SEARCH_CRAWLED_ENTRIES + 1);
        stream.seen = MAX_STREAM_ENTRIES - 1;
        crawl_ad1_recursive("image.ad1", items, &mut stream, &state, 0).unwrap();
        assert!(!stream.truncated);
        crawl_ad1_recursive("image.ad1", items, &mut stream, &state, 0).unwrap();
        assert!(stream.truncated);
        assert_eq!(stream.seen, MAX_STREAM_ENTRIES);
    }

    #[test]
    fn stream_propagates_writer_errors_and_stops_on_cancel() {
        let state = IndexingState::new();
        let mut stream = EntryStream {
            seen: 0,
            skipped_dirs: 0,
            truncated: false,
            visit: &mut |_| Err("writer failed".into()),
        };
        let items = [ad1::TreeEntry {
            item_addr: Some(121),
            ..Default::default()
        }];
        assert_eq!(
            crawl_ad1_recursive("image.ad1", &items, &mut stream, &state, 0).unwrap_err(),
            "writer failed"
        );
        state.cancel.store(true, Ordering::Relaxed);
        crawl_ad1_recursive("image.ad1", &items, &mut stream, &state, 0).unwrap();
        assert_eq!(stream.seen, 0);
        assert!(!stream.truncated);
    }

    #[test]
    fn short_directory_aliases_require_a_matching_sibling_inode() {
        use crate::common::vfs::DirEntry;
        let dir = |name: &str, inode| DirEntry {
            name: name.to_string(),
            is_directory: true,
            file_type: 4,
            inode,
        };
        let listing = [
            dir("INFORM~1", 11),
            dir("informant", 11),
            dir("OTHER~1", 12),
            dir("unrelated", 0),
        ];
        let long_names = long_directory_inodes(&listing);
        assert!(short_directory_name("INFORM~1"));
        assert!(!short_directory_name("informant"));
        assert_eq!(long_names, std::collections::HashSet::from([11]));
    }

    struct ChunkedByteSource {
        source_ref: EvidenceSourceRef,
        data: Vec<u8>,
        max_chunk: usize,
    }

    impl ChunkedByteSource {
        fn new(path: &str, data: &[u8], max_chunk: usize) -> Self {
            Self {
                source_ref: EvidenceSourceRef::LocalFile {
                    path: path.to_string(),
                },
                data: data.to_vec(),
                max_chunk,
            }
        }
    }

    impl EvidenceByteSource for ChunkedByteSource {
        fn source_ref(&self) -> EvidenceSourceRef {
            self.source_ref.clone()
        }

        fn len(&self) -> EvidenceSourceResult<u64> {
            Ok(self.data.len() as u64)
        }

        fn read_range(&self, offset: u64, size: usize) -> EvidenceSourceResult<Vec<u8>> {
            if offset > self.data.len() as u64 {
                return Err(EvidenceSourceError::InvalidRange {
                    source_id: self.source_ref.display_id(),
                    offset,
                    size: self.data.len() as u64,
                });
            }
            let start = offset as usize;
            if start >= self.data.len() {
                return Ok(Vec::new());
            }
            let requested = size.min(self.max_chunk);
            let end = start.saturating_add(requested).min(self.data.len());
            Ok(self.data[start..end].to_vec())
        }
    }

    struct DeclaredLenByteSource {
        source_ref: EvidenceSourceRef,
        declared_len: u64,
    }

    impl DeclaredLenByteSource {
        fn new(path: &str, declared_len: u64) -> Self {
            Self {
                source_ref: EvidenceSourceRef::LocalFile {
                    path: path.to_string(),
                },
                declared_len,
            }
        }
    }

    impl EvidenceByteSource for DeclaredLenByteSource {
        fn source_ref(&self) -> EvidenceSourceRef {
            self.source_ref.clone()
        }

        fn len(&self) -> EvidenceSourceResult<u64> {
            Ok(self.declared_len)
        }

        fn read_range(&self, _offset: u64, _size: usize) -> EvidenceSourceResult<Vec<u8>> {
            Ok(Vec::new())
        }
    }

    fn write_temp_file(suffix: &str, bytes: &[u8]) -> tempfile::NamedTempFile {
        let mut file = tempfile::Builder::new().suffix(suffix).tempfile().unwrap();
        file.write_all(bytes).unwrap();
        file.flush().unwrap();
        file
    }

    #[test]
    fn add_indexed_count_saturates_on_overflow() {
        assert_eq!(add_indexed_count(40, 2), 42);
        assert_eq!(add_indexed_count(u64::MAX - 1, 8), u64::MAX);
    }

    #[test]
    fn index_binary_classifier_matches_uppercase_driver_extensions() {
        let artifact = NormalizedArtifact {
            id: "driver".to_string(),
            source_ref: EvidenceSourceRef::LocalFile {
                path: "/Windows/System32/drivers/CONTOSO.SYS".to_string(),
            },
            source_id: "/Windows/System32/drivers/CONTOSO.SYS".to_string(),
            name: "CONTOSO.SYS".to_string(),
            extension: Some("SYS".to_string()),
            size: 4096,
            mime_type: None,
            type_description: "Unknown".to_string(),
            category: "unknown".to_string(),
            confidence: "low".to_string(),
            is_text: false,
            content_preview: None,
            metadata: BTreeMap::new(),
        };
        let entry = CrawledEntry {
            data_addr: None,
            doc_id: "case:/Windows/System32/drivers/CONTOSO.SYS".to_string(),
            container_path: "/cases/windows.E01".to_string(),
            container_type: "e01".to_string(),
            entry_path: "/Windows/System32/drivers/CONTOSO.SYS".to_string(),
            filename: "CONTOSO.SYS".to_string(),
            extension: "SYS".to_string(),
            size: 4096,
            modified: 0,
            is_dir: false,
            category: "unknown".to_string(),
            empty_stream: false,
            text_eligible: false,
        };

        assert!(is_index_binary_artifact(&artifact, &entry));
        assert!(is_index_binary_extension(Some("KO")));
    }

    fn disk_entry(path: &Path, category: &str, text_eligible: bool) -> CrawledEntry {
        let filename = path.file_name().unwrap().to_string_lossy().to_string();
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_lowercase();
        let size = std::fs::metadata(path).unwrap().len();

        CrawledEntry {
            data_addr: None,
            doc_id: format!("disk:{}", path.display()),
            container_path: "disk".to_string(),
            container_type: "disk".to_string(),
            entry_path: path.to_string_lossy().to_string(),
            filename,
            extension,
            size,
            modified: 0,
            is_dir: false,
            category: category.to_string(),
            empty_stream: false,
            text_eligible,
        }
    }

    fn build_docx_with_document_xml(xml: &[u8]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            zip.start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(xml).unwrap();
            zip.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[derive(Clone, Copy)]
    struct TestTiffEntry {
        tag: u16,
        field_type: u16,
        count: u32,
        value: u32,
    }

    fn push_u16_le(bytes: &mut Vec<u8>, value: u16) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn push_u32_le(bytes: &mut Vec<u8>, value: u32) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn append_ascii(bytes: &mut Vec<u8>, value: &str) -> (u32, u32) {
        let offset = bytes.len() as u32;
        bytes.extend_from_slice(value.as_bytes());
        bytes.push(0);
        (value.len() as u32 + 1, offset)
    }

    fn append_rationals(bytes: &mut Vec<u8>, values: &[(u32, u32)]) -> (u32, u32) {
        let offset = bytes.len() as u32;
        for (numerator, denominator) in values {
            push_u32_le(bytes, *numerator);
            push_u32_le(bytes, *denominator);
        }
        (values.len() as u32, offset)
    }

    fn inline_ascii_value(value: &[u8]) -> u32 {
        let mut bytes = [0u8; 4];
        for (index, byte) in value.iter().take(4).enumerate() {
            bytes[index] = *byte;
        }
        u32::from_le_bytes(bytes)
    }

    fn write_ifd_at(bytes: &mut [u8], offset: usize, entries: &[TestTiffEntry]) {
        bytes[offset..offset + 2].copy_from_slice(&(entries.len() as u16).to_le_bytes());
        for (index, entry) in entries.iter().enumerate() {
            let entry_offset = offset + 2 + index * 12;
            bytes[entry_offset..entry_offset + 2].copy_from_slice(&entry.tag.to_le_bytes());
            bytes[entry_offset + 2..entry_offset + 4]
                .copy_from_slice(&entry.field_type.to_le_bytes());
            bytes[entry_offset + 4..entry_offset + 8].copy_from_slice(&entry.count.to_le_bytes());
            bytes[entry_offset + 8..entry_offset + 12].copy_from_slice(&entry.value.to_le_bytes());
        }
        let next_offset = offset + 2 + entries.len() * 12;
        bytes[next_offset..next_offset + 4].copy_from_slice(&0u32.to_le_bytes());
    }

    fn append_ifd(bytes: &mut Vec<u8>, entries: &[TestTiffEntry]) -> u32 {
        let offset = bytes.len();
        bytes.resize(offset + 2 + entries.len() * 12 + 4, 0);
        write_ifd_at(bytes, offset, entries);
        offset as u32
    }

    fn jpeg_with_exif_search_terms() -> Vec<u8> {
        let ifd0_offset = 8usize;
        let ifd0_entries = 3usize;
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        push_u16_le(&mut tiff, 42);
        push_u32_le(&mut tiff, ifd0_offset as u32);
        tiff.resize(ifd0_offset + 2 + ifd0_entries * 12 + 4, 0);

        let (make_count, make_offset) = append_ascii(&mut tiff, "CORE");
        let (captured_count, captured_offset) = append_ascii(&mut tiff, "2026:02:16 10:01:00");
        let exif_offset = append_ifd(
            &mut tiff,
            &[TestTiffEntry {
                tag: 0x9003,
                field_type: 2,
                count: captured_count,
                value: captured_offset,
            }],
        );

        let (lat_count, lat_offset) = append_rationals(&mut tiff, &[(37, 1), (46, 1), (2964, 100)]);
        let (lon_count, lon_offset) = append_rationals(&mut tiff, &[(122, 1), (25, 1), (984, 100)]);
        let gps_offset = append_ifd(
            &mut tiff,
            &[
                TestTiffEntry {
                    tag: 0x0001,
                    field_type: 2,
                    count: 2,
                    value: inline_ascii_value(b"N\0"),
                },
                TestTiffEntry {
                    tag: 0x0002,
                    field_type: 5,
                    count: lat_count,
                    value: lat_offset,
                },
                TestTiffEntry {
                    tag: 0x0003,
                    field_type: 2,
                    count: 2,
                    value: inline_ascii_value(b"W\0"),
                },
                TestTiffEntry {
                    tag: 0x0004,
                    field_type: 5,
                    count: lon_count,
                    value: lon_offset,
                },
            ],
        );

        write_ifd_at(
            &mut tiff,
            ifd0_offset,
            &[
                TestTiffEntry {
                    tag: 0x010f,
                    field_type: 2,
                    count: make_count,
                    value: make_offset,
                },
                TestTiffEntry {
                    tag: 0x8769,
                    field_type: 4,
                    count: 1,
                    value: exif_offset,
                },
                TestTiffEntry {
                    tag: 0x8825,
                    field_type: 4,
                    count: 1,
                    value: gps_offset,
                },
            ],
        );

        let mut app1 = Vec::from(&b"Exif\0\0"[..]);
        app1.extend_from_slice(&tiff);
        let segment_len = (app1.len() + 2) as u16;

        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe1];
        jpeg.extend_from_slice(&segment_len.to_be_bytes());
        jpeg.extend_from_slice(&app1);
        jpeg.extend_from_slice(&[0xff, 0xd9]);
        jpeg
    }

    #[test]
    fn content_extraction_keeps_metadata_and_text_without_a_preview() {
        let file = write_temp_file(".txt", b"normalized artifact search text");
        let entry = disk_entry(file.path(), "text", true);

        let content = extract_content_from_container("disk", &entry);

        assert!(content.contains("Plain Text"));
        assert!(content.contains("text/plain"));
        assert!(content.contains("normalized artifact search text"));
        assert!(!content.contains("preview."));
    }

    #[test]
    fn entry_text_extraction_assembles_chunked_source() {
        let bytes = b"alpha beta gamma searchable tail";
        let file = write_temp_file(".txt", bytes);
        let source = ChunkedByteSource::new("chunked.txt", bytes, 5);
        let entry = disk_entry(file.path(), "text", true);

        let mut input = IndexInput {
            source: &source,
            size: bytes.len() as u64,
            prefix: Vec::new(),
        };
        let (content, status) = input.extract_entry_text(&entry).unwrap();
        assert_eq!(status, "extracted");

        assert_eq!(content, "alpha beta gamma searchable tail");
        // A second source read would return no bytes.
        let empty = DeclaredLenByteSource::new("chunked.txt", input.size);
        let cached = IndexInput {
            source: &empty,
            ..input
        };
        let artifact = extract_index_artifact(&cached).unwrap();
        assert_eq!(
            artifact.metadata["header.bytesRead"],
            bytes.len().to_string()
        );
    }

    #[test]
    fn oversized_plain_files_keep_a_bounded_searchable_prefix() {
        let mut bytes = vec![b'x'; MAX_TEXT_PREFIX_BYTES as usize];
        bytes[..6].copy_from_slice(b"alpha ");
        let file = write_temp_file(".log", &bytes);
        file.as_file()
            .set_len(MAX_CONTENT_SOURCE_BYTES + 1)
            .unwrap();
        let mut entry = disk_entry(file.path(), "text", true);
        let indexed = index_text("disk", &entry, true, &IndexingState::new());
        assert_eq!(indexed.coverage, "partial");
        assert!(indexed.content.starts_with("alpha "));
        assert_eq!(indexed.content.len(), MAX_CONTENT_SIZE);

        // Reads beyond the prefix would fail with a short read in this fixture.
        let source = ChunkedByteSource::new("large.log", &bytes, 8192);
        let mut input = IndexInput {
            source: &source,
            size: entry.size,
            prefix: Vec::new(),
        };
        for kind in ["e01", "ad1", "raw"] {
            entry.container_type = kind.to_string();
            let (text, status) = input.extract_entry_text(&entry).unwrap();
            assert_eq!(status, "partial");
            assert_eq!(text.len(), MAX_TEXT_PREFIX_BYTES as usize);
        }
        entry.container_type = "archive".into();
        assert_eq!(input.extract_entry_text(&entry).unwrap().1, "oversized");
    }

    #[test]
    fn prefix_whitespace_does_not_imply_the_whole_file_is_empty() {
        let mut bytes = vec![b' '; MAX_TEXT_PREFIX_BYTES as usize];
        bytes.extend_from_slice(b"unread tail");
        let file = write_temp_file(".log", &bytes);
        let entry = disk_entry(file.path(), "text", true);
        let indexed = index_text("disk", &entry, true, &IndexingState::new());
        assert_eq!(indexed.coverage, "partial");
        assert!(indexed.content.is_empty());
    }

    #[test]
    fn non_streaming_formats_still_require_bounded_complete_input() {
        for ext in [".plist", ".rtf", ".zip"] {
            let file = write_temp_file(ext, b"header");
            file.as_file()
                .set_len(MAX_CONTENT_SOURCE_BYTES + 1)
                .unwrap();
            let entry = make_disk_entry(file.path()).unwrap();
            let indexed = index_text("disk", &entry, true, &IndexingState::new());
            assert_eq!(indexed.coverage, "oversized");
            assert!(indexed.content.is_empty());
        }
    }

    #[test]
    fn common_plain_filenames_are_searchable_without_a_category_override() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "README",
            "HOSTS",
            "example.INF",
            "app.config",
            "system.manifest",
            "link.url",
        ] {
            let path = dir.path().join(name);
            std::fs::write(&path, "searchable text").unwrap();
            let entry = make_disk_entry(&path).unwrap();
            let indexed = index_text("disk", &entry, true, &IndexingState::new());
            assert_eq!(indexed.coverage, "extracted", "{name}");
            assert_eq!(indexed.content, "searchable text");
        }
    }

    #[test]
    fn docx_text_extraction_uses_bounded_xml_scan() {
        let mut xml = vec![b'a'; MAX_CONTENT_SOURCE_BYTES as usize];
        xml.extend_from_slice(b"<w:t>late searchable text</w:t>");
        let docx = build_docx_with_document_xml(&xml);
        let (content, status) = super::super::extract::extract(&docx, "docx", "document");
        assert_ne!(status, "extracted");
        assert!(!content.contains("late searchable text"));
    }

    #[test]
    fn missing_entry_is_unreadable() {
        let file = write_temp_file(".txt", b"text");
        let entry = disk_entry(file.path(), "text", true);
        drop(file);
        let state = IndexingState::new();
        assert_eq!(
            index_text("disk", &entry, true, &state).coverage,
            "unreadable"
        );
        assert_eq!(state.content_errors.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn oversized_source_is_distinguishable_from_exact_limit() {
        let source = DeclaredLenByteSource::new("oversized.txt", MAX_CONTENT_SOURCE_BYTES + 4096);
        assert!(checked_entry_length(&source, 0).unwrap() > MAX_CONTENT_SOURCE_BYTES);
    }

    #[test]
    fn stale_lengths_are_never_reported_as_extracted() {
        let source = ChunkedByteSource::new("stale.txt", b"actual", 2);
        assert!(checked_entry_length(&source, 1).is_err());
        assert!(checked_entry_length(&source, 10).is_err());
        assert_eq!(checked_entry_length(&source, 6).unwrap(), 6);
    }

    #[test]
    fn missing_disk_input_fails_the_inventory() {
        let dir = tempfile::tempdir().unwrap();
        assert!(crawl_disk_files(&[dir.path().join("absent").display().to_string()]).is_err());
    }

    #[test]
    fn crawl_disk_dir_limited_skips_beyond_depth_limit() {
        let dir = tempfile::tempdir().unwrap();
        let mut current = dir.path().to_path_buf();
        for index in 0..=MAX_SEARCH_CRAWL_DEPTH + 1 {
            current = current.join(format!("d{index}"));
            std::fs::create_dir(&current).unwrap();
        }
        std::fs::write(current.join("too-deep.txt"), b"search text").unwrap();

        let mut entries = Vec::new();
        assert!(crawl_disk_path(dir.path(), &mut entries, 0).is_err());

        assert!(entries.is_empty());
    }

    #[test]
    fn artifact_indicator_metadata_is_searchable() {
        let file = write_temp_file(
            ".txt",
            b"Contact admin@example.com from 192.168.1.10 and visit https://example.com/login",
        );
        let entry = disk_entry(file.path(), "text", true);

        let content = extract_content_from_container("disk", &entry);

        assert!(content.contains("indicators.emailCount:1"));
        assert!(content.contains("indicators.emails:admin@example.com"));
        assert!(content.contains("indicators.ipv4:192.168.1.10"));
        assert!(content.contains("indicators.urls:https://example.com/login"));
    }

    #[test]
    fn linux_machine_info_artifact_metadata_is_searchable() {
        let dir = tempfile::tempdir().unwrap();
        let etc_dir = dir.path().join("etc");
        std::fs::create_dir(&etc_dir).unwrap();
        let path = etc_dir.join("machine-info");
        std::fs::write(
            &path,
            br#"PRETTY_HOSTNAME="Case Workstation"
CHASSIS=desktop
LOCATION="Lab 3"
"#,
        )
        .unwrap();
        let entry = disk_entry(&path, "config", true);

        let content = extract_content_from_container("disk", &entry);

        assert!(content.contains("Linux Machine Information"));
        assert!(content.contains("system.prettyHostname:Case Workstation"));
        assert!(content.contains("system.chassis:desktop"));
        assert!(content.contains("system.location:Lab 3"));
    }

    #[test]
    fn macos_preferences_identity_metadata_is_searchable() {
        let dir = tempfile::tempdir().unwrap();
        let prefs_dir = dir
            .path()
            .join("Library")
            .join("Preferences")
            .join("SystemConfiguration");
        std::fs::create_dir_all(&prefs_dir).unwrap();
        let path = prefs_dir.join("preferences.plist");
        std::fs::write(
            &path,
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>System</key>
  <dict>
    <key>System</key>
    <dict>
      <key>ComputerName</key><string>Case MacBook</string>
      <key>HostName</key><string>case-macbook.example.test</string>
      <key>LocalHostName</key><string>Case-MacBook</string>
    </dict>
  </dict>
</dict>
</plist>
"#,
        )
        .unwrap();
        let entry = disk_entry(&path, "config", true);

        let content = extract_content_from_container("disk", &entry);

        assert!(content.contains("macOS System Identity"));
        assert!(content.contains("system.computerName:Case MacBook"));
        assert!(content.contains("system.hostname:case-macbook.example.test"));
        assert!(content.contains("system.localHostname:Case-MacBook"));
    }

    #[test]
    fn binary_index_metadata_flattens_driver_fields_for_search() {
        let mut version_info = BTreeMap::new();
        version_info.insert("CompanyName".to_string(), "Contoso Driver Labs".to_string());
        version_info.insert("OriginalFilename".to_string(), "contosoflt.sys".to_string());

        let info = BinaryInfo {
            path: "case.ad1:/Windows/System32/drivers/contosoflt.sys".to_string(),
            format: BinaryFormat::PE64,
            architecture: "x86_64".to_string(),
            is_64bit: true,
            entry_point: Some(0x140001000),
            imports: vec![crate::viewer::document::binary::ImportInfo {
                library: "fltmgr.sys".to_string(),
                functions: vec!["FltRegisterFilter".to_string()],
                function_count: 1,
            }],
            exports: vec![crate::viewer::document::binary::ExportInfo {
                name: "DriverEntry".to_string(),
                ordinal: None,
                address: 0x1000,
            }],
            sections: vec![crate::viewer::document::binary::SectionInfo {
                name: ".text".to_string(),
                virtual_address: 0x1000,
                virtual_size: 0x2000,
                raw_size: 0x2000,
                characteristics: "0x60000020".to_string(),
                characteristics_detail: vec![
                    "contains-code".to_string(),
                    "executable".to_string(),
                    "readable".to_string(),
                ],
                entropy: Some(6.125),
            }],
            strings: vec![
                "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\contosoflt".to_string(),
                "\\Registry\\Machine\\System\\ControlSet001\\Services\\legacyflt\\Parameters"
                    .to_string(),
                "\\Device\\ContosoFilter".to_string(),
                "\\DosDevices\\ContosoFilter".to_string(),
                r"C:\agent\_work\drivers\contosoflt\objfre\amd64\contosoflt.pdb".to_string(),
                "https://drivers.example.test/support".to_string(),
                "{12345678-9abc-def0-1234-56789abcdef0}".to_string(),
            ],
            file_size: 4096,
            pe_timestamp: Some(1_717_260_000),
            pe_checksum: Some(0x1234abcd),
            pe_subsystem: Some("Native".to_string()),
            pe_linker_version: Some("14.38".to_string()),
            pe_os_version: Some("10.0".to_string()),
            pe_image_version: Some("10.0".to_string()),
            pe_subsystem_version: Some("10.0".to_string()),
            pe_image_base: Some(0x140000000),
            pe_section_alignment: Some(4096),
            pe_file_alignment: Some(512),
            pe_size_of_image: Some(32768),
            pe_size_of_headers: Some(1024),
            pe_dll_characteristics: Some("0x2140".to_string()),
            pe_dll_characteristics_detail: vec![
                "dynamic-base".to_string(),
                "nx-compatible".to_string(),
                "wdm-driver".to_string(),
            ],
            pe_certificate_table_size: Some(4096),
            pe_is_driver: true,
            pe_driver_type: Some("File system minifilter driver".to_string()),
            pe_driver_indicators: vec![
                "driver file extension".to_string(),
                "file-system filter driver APIs".to_string(),
            ],
            pe_version_info: version_info,
            macho_cpu_type: None,
            macho_filetype: None,
            linux_module_info: None,
            has_debug_info: false,
            is_stripped: true,
            has_code_signing: true,
        };

        let artifact = NormalizedArtifact {
            id: "driver".to_string(),
            source_ref: crate::common::EvidenceSourceRef::LocalFile {
                path: "/Windows/System32/drivers/contosoflt.sys".to_string(),
            },
            source_id: "/Windows/System32/drivers/contosoflt.sys".to_string(),
            name: "contosoflt.sys".to_string(),
            extension: Some("sys".to_string()),
            size: info.file_size,
            mime_type: None,
            type_description: "Windows Driver Artifact".to_string(),
            category: "system".to_string(),
            confidence: "high".to_string(),
            is_text: false,
            content_preview: None,
            metadata: index_binary_artifact_metadata_from_info(&info),
        };

        let content = artifact_search_terms(&artifact).join("\n");

        assert!(content.contains("binary.indexAnalysisStatus:parsed"));
        assert!(content.contains("binary.format:PE64"));
        assert!(content.contains("binary.importLibraries:fltmgr.sys"));
        assert!(content.contains("binary.exports:DriverEntry"));
        assert!(content.contains("binary.sections:.text"));
        assert!(content.contains("pe.linkerVersion:14.38"));
        assert!(content.contains("pe.imageBase:0x140000000"));
        assert!(content.contains("pe.dllCharacteristics:0x2140"));
        assert!(
            content.contains("pe.dllCharacteristicsDetail:dynamic-base; nx-compatible; wdm-driver")
        );
        assert!(content.contains("pe.certificateTableSize:4096"));
        assert!(content.contains("pe.isDriver:true"));
        assert!(content.contains("pe.driverType:File system minifilter driver"));
        assert!(content
            .contains("pe.driverIndicators:driver file extension; file-system filter driver APIs"));
        assert!(content.contains("pe.version.CompanyName:Contoso Driver Labs"));
        assert!(content.contains("pe.version.OriginalFilename:contosoflt.sys"));
        assert!(content.contains(
            "binary.strings:\\Registry\\Machine\\System\\CurrentControlSet\\Services\\contosoflt"
        ));
        assert!(content.contains("pe.driverServiceNames:contosoflt; legacyflt"));
        assert!(content.contains("pe.driverDeviceNames:ContosoFilter"));
        assert!(content.contains("pe.driverDosDeviceNames:ContosoFilter"));
        assert!(content.contains("pe.driverRegistryPaths:Registry\\Machine\\System\\CurrentControlSet\\Services\\contosoflt; Registry\\Machine\\System\\ControlSet001\\Services\\legacyflt\\Parameters"));
        assert!(content.contains(
            r"pe.driverPdbPaths:C:\agent\_work\drivers\contosoflt\objfre\amd64\contosoflt.pdb"
        ));
        assert!(content.contains("pe.driverUrls:https://drivers.example.test/support"));
        assert!(content.contains("pe.driverGuids:{12345678-9ABC-DEF0-1234-56789ABCDEF0}"));
    }

    #[test]
    fn binary_index_metadata_flattens_linux_module_fields_for_search() {
        let info = BinaryInfo {
            path: "case.e01:/lib/modules/6.8.0/kernel/drivers/net/coretap.ko".to_string(),
            format: BinaryFormat::ELF64,
            architecture: "x86_64".to_string(),
            is_64bit: true,
            entry_point: Some(0x400000),
            imports: vec![],
            exports: vec![],
            sections: vec![],
            strings: vec![],
            file_size: 8192,
            pe_timestamp: None,
            pe_checksum: None,
            pe_subsystem: None,
            pe_linker_version: None,
            pe_os_version: None,
            pe_image_version: None,
            pe_subsystem_version: None,
            pe_image_base: None,
            pe_section_alignment: None,
            pe_file_alignment: None,
            pe_size_of_image: None,
            pe_size_of_headers: None,
            pe_dll_characteristics: None,
            pe_dll_characteristics_detail: vec![],
            pe_certificate_table_size: None,
            pe_is_driver: false,
            pe_driver_type: None,
            pe_driver_indicators: vec![],
            pe_version_info: BTreeMap::new(),
            macho_cpu_type: None,
            macho_filetype: None,
            linux_module_info: Some(crate::viewer::document::binary::LinuxModuleInfo {
                detected: true,
                names: vec!["coretap".to_string()],
                versions: vec!["1.2.3".to_string()],
                vermagic: vec!["6.8.0 SMP mod_unload".to_string()],
                licenses: vec!["GPL".to_string()],
                authors: vec!["CORE Lab".to_string()],
                descriptions: vec!["CORE packet capture tap".to_string()],
                aliases: vec!["pci:v00008086d*".to_string()],
                dependencies: vec!["cfg80211".to_string(), "rfkill".to_string()],
                firmware: vec!["coretap.bin".to_string()],
                signers: vec!["CORE Lab".to_string()],
                signatures: vec!["sig_hashalgo=sha256".to_string()],
            }),
            has_debug_info: false,
            is_stripped: true,
            has_code_signing: false,
        };

        let artifact = NormalizedArtifact {
            id: "module".to_string(),
            source_ref: crate::common::EvidenceSourceRef::LocalFile {
                path: "/lib/modules/6.8.0/kernel/drivers/net/coretap.ko".to_string(),
            },
            source_id: "/lib/modules/6.8.0/kernel/drivers/net/coretap.ko".to_string(),
            name: "coretap.ko".to_string(),
            extension: Some("ko".to_string()),
            size: info.file_size,
            mime_type: None,
            type_description: "Linux Kernel Module".to_string(),
            category: "system".to_string(),
            confidence: "high".to_string(),
            is_text: false,
            content_preview: None,
            metadata: index_binary_artifact_metadata_from_info(&info),
        };

        let content = artifact_search_terms(&artifact).join("\n");

        assert!(content.contains("linux.moduleDetected:true"));
        assert!(content.contains("linux.moduleNames:coretap"));
        assert!(content.contains("linux.moduleVersions:1.2.3"));
        assert!(content.contains("linux.moduleVermagic:6.8.0 SMP mod_unload"));
        assert!(content.contains("linux.moduleLicenses:GPL"));
        assert!(content.contains("linux.moduleAuthors:CORE Lab"));
        assert!(content.contains("linux.moduleDescriptions:CORE packet capture tap"));
        assert!(content.contains("linux.moduleAliases:pci:v00008086d*"));
        assert!(content.contains("linux.moduleDependencies:cfg80211; rfkill"));
        assert!(content.contains("linux.moduleFirmware:coretap.bin"));
        assert!(content.contains("linux.moduleSigners:CORE Lab"));
        assert!(content.contains("linux.moduleSignatures:sig_hashalgo=sha256"));
    }

    #[test]
    fn pdf_magic_indexes_artifact_metadata_without_plain_text_preview() {
        let file = write_temp_file(".pdf", b"%PDF-1.7\nnot a complete pdf");
        let entry = disk_entry(file.path(), "document", true);

        let content = extract_content_from_container("disk", &entry);

        assert!(content.contains("PDF Document"));
        assert!(content.contains("application/pdf"));
        assert!(content.contains("pdf.version:1.7"));
        assert!(!content.contains("not a complete pdf"));
    }

    #[test]
    fn image_artifact_metadata_is_searchable_even_when_not_text_eligible() {
        let mut bytes = Vec::from(&b"\x89PNG\r\n\x1a\n"[..]);
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&320u32.to_be_bytes());
        bytes.extend_from_slice(&200u32.to_be_bytes());
        bytes.extend_from_slice(&[8, 2, 0, 0, 0]);
        let file = write_temp_file(".png", &bytes);
        let entry = disk_entry(file.path(), "image", false);

        let content = extract_content_from_container("disk", &entry);

        assert!(content.contains("PNG Image"));
        assert!(content.contains("image/png"));
        assert!(content.contains("image.dimensions:320x200"));
        assert!(content.contains("image.width:320"));
    }

    #[test]
    fn jpeg_exif_artifact_metadata_is_searchable() {
        let file = write_temp_file(".jpg", &jpeg_with_exif_search_terms());
        let entry = disk_entry(file.path(), "image", false);

        let content = extract_content_from_container("disk", &entry);

        assert!(content.contains("JPEG Image"));
        assert!(content.contains("exif.make:CORE"));
        assert!(content.contains("exif.dateTimeOriginal:2026:02:16 10:01:00"));
        assert!(content.contains("gps.latitude:37.774900"));
        assert!(content.contains("gps.longitude:-122.419400"));
    }

    #[test]
    fn sqlite_artifact_metadata_is_searchable() {
        let mut bytes = vec![0u8; 100];
        bytes[..16].copy_from_slice(b"SQLite format 3\0");
        bytes[16..18].copy_from_slice(&4096u16.to_be_bytes());
        bytes[18] = 1;
        bytes[19] = 1;
        bytes[28..32].copy_from_slice(&12u32.to_be_bytes());
        bytes[56..60].copy_from_slice(&1u32.to_be_bytes());
        let file = write_temp_file(".sqlite", &bytes);
        let entry = disk_entry(file.path(), "database", false);

        let content = extract_content_from_container("disk", &entry);

        assert!(content.contains("SQLite Database"));
        assert!(content.contains("sqlite.pageSize:4096"));
        assert!(content.contains("sqlite.pageCount:12"));
        assert!(content.contains("sqlite.textEncoding:UTF-8"));
    }

    #[test]
    fn email_artifact_metadata_is_searchable() {
        let file = write_temp_file(
            ".eml",
            b"From: Alice <alice@example.com>\r\nTo: Bob <bob@example.com>\r\nSubject: Quarterly update\r\nMessage-ID: <msg-1@example.com>\r\n\r\nBody",
        );
        let entry = disk_entry(file.path(), "email", true);

        let content = extract_content_from_container("disk", &entry);

        assert!(content.contains("Email Message"));
        assert!(content.contains("email.from:Alice <alice@example.com>"));
        assert!(content.contains("email.subject:Quarterly update"));
        assert!(content.contains("email.messageId:<msg-1@example.com>"));
    }

    #[test]
    fn truncate_index_content_preserves_utf8_boundaries() {
        let mut text = "a".repeat(MAX_CONTENT_SIZE - 1);
        text.push('é');
        text.push_str("tail");

        let truncated = truncate_index_content(text);

        assert_eq!(truncated.len(), MAX_CONTENT_SIZE - 1);
        assert!(truncated.is_char_boundary(truncated.len()));
        assert!(truncated.ends_with('a'));
    }
}
