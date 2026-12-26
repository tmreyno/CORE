// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Virtual Filesystem commands for mounting and browsing disk images.
//!
//! ## VFS Handle Pool
//!
//! A global handle pool (`VFS_POOL`) caches opened VFS instances so that
//! `vfs_list_dir` and `vfs_read_file` do not re-open (and re-parse all
//! segment headers of) the container on every call. Handles are inserted
//! on first use and can be explicitly evicted with `vfs_close_container`.

pub mod export_audit;

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use parking_lot::RwLock as PLRwLock;
use tracing::debug;

use crate::common::vfs::{DirEntry, FileAttr, VirtualFileSystem};
use crate::ewf;
use crate::raw;

// =============================================================================
// VFS Handle Pool
// =============================================================================

/// Maximum number of cached VFS handles before LRU eviction
const VFS_POOL_MAX_ENTRIES: usize = 32;
/// Maximum bytes returned by a single mounted-VFS file read command.
const VFS_MAX_READ_BYTES: usize = 16 * 1024 * 1024;

fn checked_vfs_read_size(file_size: u64, offset: u64, requested: usize) -> Result<usize, String> {
    if requested > VFS_MAX_READ_BYTES {
        return Err(format!(
            "VFS read request is too large: {requested} bytes > {VFS_MAX_READ_BYTES} bytes"
        ));
    }

    if offset > file_size {
        return Err(format!(
            "VFS read offset is beyond EOF: offset {offset} > file size {file_size}"
        ));
    }

    if offset == file_size {
        return Ok(0);
    }

    let remaining = file_size - offset;
    usize::try_from(remaining.min(requested as u64))
        .map_err(|_| "VFS read range is too large for this platform".to_string())
}

fn ensure_vfs_read_len(actual: usize, expected: usize, file_path: &str) -> Result<(), String> {
    if actual == expected {
        return Ok(());
    }

    if actual < expected {
        Err(format!(
            "VFS backend returned incomplete data for {file_path}: expected {expected} bytes, received {actual}"
        ))
    } else {
        Err(format!(
            "VFS backend returned too many bytes for {file_path}: requested {expected}, received {actual}"
        ))
    }
}

/// Type-erased VFS wrapper for the handle pool
enum PooledVfsKind {
    Ewf(ewf::vfs::EwfVfs),
    Raw(raw::vfs::RawVfs),
}

/// Cached VFS handle with directory/attribute metadata caches
struct PooledVfs {
    inner: PooledVfsKind,
    /// Container type tag for diagnostics / logging
    #[allow(dead_code)]
    container_type: &'static str,
    /// Cached file attributes (path → FileAttr)
    attr_cache: PLRwLock<HashMap<String, FileAttr>>,
    /// Cached directory listings (path → Vec<DirEntry>)
    dir_cache: PLRwLock<HashMap<String, Vec<DirEntry>>>,
    /// Monotonically increasing access counter for LRU eviction
    access_count: std::sync::atomic::AtomicU64,
}

impl PooledVfs {
    fn new_ewf(vfs: ewf::vfs::EwfVfs) -> Self {
        Self {
            inner: PooledVfsKind::Ewf(vfs),
            container_type: "e01",
            attr_cache: PLRwLock::new(HashMap::new()),
            dir_cache: PLRwLock::new(HashMap::new()),
            access_count: std::sync::atomic::AtomicU64::new(1),
        }
    }

    fn new_raw(vfs: raw::vfs::RawVfs) -> Self {
        Self {
            inner: PooledVfsKind::Raw(vfs),
            container_type: "raw",
            attr_cache: PLRwLock::new(HashMap::new()),
            dir_cache: PLRwLock::new(HashMap::new()),
            access_count: std::sync::atomic::AtomicU64::new(1),
        }
    }

    fn touch(&self) {
        self.access_count
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Cached getattr — returns from cache or queries VFS and caches result
    fn getattr_cached(&self, path: &str) -> Result<FileAttr, String> {
        let norm = crate::common::vfs::normalize_path(path);
        if let Some(attr) = self.attr_cache.read().get(&norm) {
            return Ok(attr.clone());
        }
        let attr = match &self.inner {
            PooledVfsKind::Ewf(v) => v.getattr(&norm),
            PooledVfsKind::Raw(v) => v.getattr(&norm),
        }
        .map_err(|e| format!("{:?}", e))?;
        self.attr_cache.write().insert(norm, attr.clone());
        Ok(attr)
    }

    /// Cached readdir — returns from cache or queries VFS and caches result
    fn readdir_cached(&self, path: &str) -> Result<Vec<DirEntry>, String> {
        let norm = crate::common::vfs::normalize_path(path);
        if let Some(entries) = self.dir_cache.read().get(&norm) {
            return Ok(entries.clone());
        }
        let entries = match &self.inner {
            PooledVfsKind::Ewf(v) => v.readdir(&norm),
            PooledVfsKind::Raw(v) => v.readdir(&norm),
        }
        .map_err(|e| format!("{:?}", e))?;
        self.dir_cache.write().insert(norm, entries.clone());
        Ok(entries)
    }

    /// Read file data (not cached — too large)
    fn read(&self, path: &str, offset: u64, size: usize) -> Result<Vec<u8>, String> {
        match &self.inner {
            PooledVfsKind::Ewf(v) => v.read(path, offset, size),
            PooledVfsKind::Raw(v) => v.read(path, offset, size),
        }
        .map_err(|e| format!("{:?}", e))
    }
}

/// Global VFS handle pool — avoids re-opening containers on every call
static VFS_POOL: LazyLock<PLRwLock<HashMap<String, Arc<PooledVfs>>>> =
    LazyLock::new(|| PLRwLock::new(HashMap::with_capacity(16)));

/// Discard handles from a prior inventory. Active readers keep their own Arc.
pub(crate) fn invalidate_evidence_under(directory: &std::path::Path) {
    VFS_POOL
        .write()
        .retain(|path, _| !std::path::Path::new(path).starts_with(directory));
    ffx_ad1::invalidate_sessions_under(directory);
    crate::containers::invalidate_byte_sources_under(directory);
}

/// Get or open a VFS handle for the given container path
fn get_or_open_vfs(container_path: &str) -> Result<Arc<PooledVfs>, String> {
    // Fast path: check pool with read lock
    {
        let pool = VFS_POOL.read();
        if let Some(handle) = pool.get(container_path) {
            handle.touch();
            return Ok(Arc::clone(handle));
        }
    }

    // Slow path: open the container and insert into pool
    let container_type = if ewf::is_ewf(container_path).unwrap_or(false) {
        "e01"
    } else if raw::is_raw(container_path).unwrap_or(false) {
        "raw"
    } else {
        return Err(format!("Unsupported container type: {}", container_path));
    };

    debug!(
        "[vfs_pool] Opening {} container: {}",
        container_type, container_path
    );

    let pooled = if container_type == "e01" {
        let vfs = ewf::vfs::EwfVfs::open(container_path)
            .map_err(|e| format!("Failed to open E01: {:?}", e))?;
        PooledVfs::new_ewf(vfs)
    } else {
        let vfs = raw::vfs::RawVfs::open_with_physical_fallback(container_path)
            .map_err(|e| format!("Failed to open raw: {:?}", e))?;
        PooledVfs::new_raw(vfs)
    };

    let handle = Arc::new(pooled);

    // Insert into pool, evicting LRU if at capacity
    {
        let mut pool = VFS_POOL.write();
        if pool.len() >= VFS_POOL_MAX_ENTRIES {
            evict_lru_vfs(&mut pool);
        }
        pool.insert(container_path.to_string(), Arc::clone(&handle));
    }

    debug!(
        "[vfs_pool] Cached handle for {} (pool size: {})",
        container_path,
        VFS_POOL.read().len()
    );

    Ok(handle)
}

/// Evict the least-recently-used VFS handle from the pool
fn evict_lru_vfs(pool: &mut HashMap<String, Arc<PooledVfs>>) {
    if let Some((key, _)) = pool
        .iter()
        .min_by_key(|(_, v)| v.access_count.load(std::sync::atomic::Ordering::Relaxed))
        .map(|(k, v)| (k.clone(), v.clone()))
    {
        debug!("[vfs_pool] Evicting LRU handle: {}", key);
        pool.remove(&key);
    }
}

/// VFS entry returned to the frontend
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VfsEntry {
    /// Entry name
    pub name: String,
    /// Full path within the VFS
    pub path: String,
    /// Is this a directory?
    pub is_dir: bool,
    /// File size (0 for directories)
    pub size: u64,
    /// NTFS-specific values retain exact timestamps separately for each attribute.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ntfs: Option<Box<crate::common::filesystem::ntfs_driver::NtfsMetadata>>,
    /// File type hint (from extension or magic)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_type: Option<String>,
}

/// Partition information for mounted disk images
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VfsPartitionInfo {
    /// Partition number (1-based)
    pub number: u32,
    /// Mount name (e.g., "Partition1_NTFS")
    pub mount_name: String,
    /// Filesystem type (NTFS, FAT32, etc.)
    pub fs_type: String,
    /// Partition size in bytes
    pub size: u64,
    /// Start offset in the disk image
    pub start_offset: u64,
    /// Root path to list for this node. Physical-mode images use "/" so the
    /// frontend can show the exposed raw virtual file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_path: Option<String>,
}

/// Information about a mounted disk image
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VfsMountInfo {
    /// Container path
    pub container_path: String,
    /// Container type (e01, raw, etc.)
    pub container_type: String,
    /// Total disk size
    pub disk_size: u64,
    /// Detected partitions
    pub partitions: Vec<VfsPartitionInfo>,
    /// Mount mode (physical or filesystem)
    pub mode: String,
}

fn physical_vfs_partition(disk_size: u64) -> VfsPartitionInfo {
    VfsPartitionInfo {
        number: 1,
        mount_name: "Physical Image".to_string(),
        fs_type: "Raw sectors".to_string(),
        size: disk_size,
        start_offset: 0,
        root_path: Some("/".to_string()),
    }
}

/// Mount a disk image (E01/Raw) and return partition information.
///
/// This also pre-populates the VFS handle pool so that subsequent
/// `vfs_list_dir` / `vfs_read_file` calls reuse the opened handle.
#[tauri::command]
pub async fn vfs_mount_image(
    #[allow(non_snake_case)] containerPath: String,
) -> Result<VfsMountInfo, String> {
    debug!("[vfs_mount_image] Starting mount for: {}", containerPath);

    tauri::async_runtime::spawn_blocking(move || {
        let container_type = if ewf::is_ewf(&containerPath).unwrap_or(false) {
            "e01"
        } else if raw::is_raw(&containerPath).unwrap_or(false) {
            "raw"
        } else {
            return Err(format!("Unsupported container type for VFS: {}", containerPath));
        };

        debug!("[vfs_mount_image] Container type: {}", container_type);

        // Try to mount with filesystem mode first
        let (partitions, mode, disk_size) = if container_type == "e01" {
            debug!("[vfs_mount_image] Opening E01 in filesystem mode...");
            match ewf::vfs::EwfVfs::open_filesystem(&containerPath) {
                Ok(vfs) => {
                    debug!("[vfs_mount_image] E01 opened successfully in filesystem mode");

                    // Get disk size from the VFS
                    let disk_size = vfs.disk_size().unwrap_or(0);
                    debug!("[vfs_mount_image] Disk size from vfs.disk_size(): {} bytes", disk_size);

                    let parts: Vec<VfsPartitionInfo> = vfs
                        .mounted_partitions()
                        .map(|(name, entry, fs_type)| VfsPartitionInfo {
                            number: entry.number,
                            mount_name: name.to_string(),
                            fs_type,
                            size: entry.size,
                            start_offset: entry.start_offset,
                            root_path: None,
                        })
                        .collect();

                    let mode = if parts.is_empty() { "physical" } else { "filesystem" };
                    debug!("[vfs_mount_image] Mode: {}, Partitions: {}, Disk size: {}", mode, parts.len(), disk_size);

                    if parts.is_empty() {
                        debug!("[vfs_mount_image] No mounted filesystems; reopening E01 in physical mode");
                        match ewf::vfs::EwfVfs::open_physical(&containerPath) {
                            Ok(physical_vfs) => {
                                let physical_disk_size = physical_vfs.disk_size().unwrap_or(disk_size);
                                {
                                    let mut pool = VFS_POOL.write();
                                    if pool.len() >= VFS_POOL_MAX_ENTRIES {
                                        evict_lru_vfs(&mut pool);
                                    }
                                    pool.insert(
                                        containerPath.clone(),
                                        Arc::new(PooledVfs::new_ewf(physical_vfs)),
                                    );
                                }
                                (
                                    vec![physical_vfs_partition(physical_disk_size)],
                                    "physical".to_string(),
                                    physical_disk_size,
                                )
                            }
                            Err(e) => return Err(format!("Failed to mount E01: {:?}", e)),
                        }
                    } else {
                        // Store in VFS pool for reuse by vfs_list_dir / vfs_read_file
                        {
                            let mut pool = VFS_POOL.write();
                            if pool.len() >= VFS_POOL_MAX_ENTRIES {
                                evict_lru_vfs(&mut pool);
                            }
                            pool.insert(containerPath.clone(), Arc::new(PooledVfs::new_ewf(vfs)));
                        }

                        (parts, mode.to_string(), disk_size)
                    }
                }
                Err(e) => {
                    debug!("[vfs_mount_image] Filesystem mode failed: {:?}, falling back to physical mode", e);
                    // Fall back to physical mode
                    match ewf::vfs::EwfVfs::open_physical(&containerPath) {
                        Ok(vfs) => {
                            debug!("[vfs_mount_image] Physical mode opened");
                            // Get disk size from disk_size() method
                            let disk_size = vfs.disk_size().unwrap_or(0);
                            debug!("[vfs_mount_image] Physical mode disk size: {} bytes", disk_size);

                            // Store in VFS pool
                            {
                                let mut pool = VFS_POOL.write();
                                if pool.len() >= VFS_POOL_MAX_ENTRIES {
                                    evict_lru_vfs(&mut pool);
                                }
                                pool.insert(containerPath.clone(), Arc::new(PooledVfs::new_ewf(vfs)));
                            }

                            (
                                vec![physical_vfs_partition(disk_size)],
                                "physical".to_string(),
                                disk_size,
                            )
                        }
                        Err(e) => return Err(format!("Failed to mount E01: {:?}", e)),
                    }
                }
            }
        } else {
            // Raw image
            match raw::vfs::RawVfs::open_filesystem(&containerPath) {
                Ok(vfs) => {
                    let parts: Vec<VfsPartitionInfo> = vfs.readdir("/")
                        .unwrap_or_default()
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| e.is_directory)
                        .map(|(idx, e)| {
                            let fs_type = e.name.split('_').next_back().unwrap_or("Unknown").to_string();
                            VfsPartitionInfo {
                                number: (idx + 1) as u32,
                                mount_name: e.name.clone(),
                                fs_type,
                                size: 0,
                                start_offset: 0,
                                root_path: None,
                            }
                        })
                        .collect();

                    let mode = if parts.is_empty() { "physical" } else { "filesystem" };
                    if parts.is_empty() {
                        match raw::vfs::RawVfs::open(&containerPath) {
                            Ok(physical_vfs) => {
                                let disk_size = std::fs::metadata(&containerPath)
                                    .map(|m| m.len())
                                    .unwrap_or(0);
                                {
                                    let mut pool = VFS_POOL.write();
                                    if pool.len() >= VFS_POOL_MAX_ENTRIES {
                                        evict_lru_vfs(&mut pool);
                                    }
                                    pool.insert(
                                        containerPath.clone(),
                                        Arc::new(PooledVfs::new_raw(physical_vfs)),
                                    );
                                }
                                (
                                    vec![physical_vfs_partition(disk_size)],
                                    "physical".to_string(),
                                    disk_size,
                                )
                            }
                            Err(e) => return Err(format!("Failed to mount raw image: {:?}", e)),
                        }
                    } else {
                        let disk_size = std::fs::metadata(&containerPath)
                            .map(|m| m.len())
                            .unwrap_or(0);
                        // Store in VFS pool
                        {
                            let mut pool = VFS_POOL.write();
                            if pool.len() >= VFS_POOL_MAX_ENTRIES {
                                evict_lru_vfs(&mut pool);
                            }
                            pool.insert(containerPath.clone(), Arc::new(PooledVfs::new_raw(vfs)));
                        }

                        (parts, mode.to_string(), disk_size)
                    }
                }
                Err(_) => {
                    match raw::vfs::RawVfs::open(&containerPath) {
                        Ok(vfs) => {
                            let disk_size = std::fs::metadata(&containerPath)
                                .map(|m| m.len())
                                .unwrap_or(0);
                            // Store in VFS pool
                            {
                                let mut pool = VFS_POOL.write();
                                if pool.len() >= VFS_POOL_MAX_ENTRIES {
                                    evict_lru_vfs(&mut pool);
                                }
                                pool.insert(containerPath.clone(), Arc::new(PooledVfs::new_raw(vfs)));
                            }
                            (
                                vec![physical_vfs_partition(disk_size)],
                                "physical".to_string(),
                                disk_size,
                            )
                        }
                        Err(e) => return Err(format!("Failed to mount raw image: {:?}", e)),
                    }
                }
            }
        };

        Ok(VfsMountInfo {
            container_path: containerPath,
            container_type: container_type.to_string(),
            disk_size,
            partitions,
            mode,
        })
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

/// List directory contents in a mounted VFS.
///
/// Uses the VFS handle pool to avoid re-opening the container on every call.
#[tauri::command]
pub async fn vfs_list_dir(
    #[allow(non_snake_case)] containerPath: String,
    #[allow(non_snake_case)] dirPath: String,
) -> Result<Vec<VfsEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let handle = get_or_open_vfs(&containerPath)?;

        let dir_entries = handle.readdir_cached(&dirPath)?;

        let entries: Result<Vec<VfsEntry>, String> = dir_entries
            .into_iter()
            .map(|e| {
                let full_path = if dirPath == "/" {
                    format!("/{}", e.name)
                } else {
                    format!("{}/{}", dirPath, e.name)
                };

                let attr = handle.getattr_cached(&full_path)?;

                Ok(VfsEntry {
                    name: e.name,
                    path: full_path,
                    is_dir: e.is_directory,
                    size: attr.size,
                    ntfs: attr.ntfs,
                    file_type: None,
                })
            })
            .collect();

        entries
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

/// Read file content from a mounted VFS.
///
/// Uses the VFS handle pool to avoid re-opening the container on every call.
#[tauri::command]
pub async fn vfs_read_file(
    #[allow(non_snake_case)] containerPath: String,
    #[allow(non_snake_case)] filePath: String,
    offset: u64,
    length: usize,
) -> Result<Vec<u8>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let handle = get_or_open_vfs(&containerPath)?;
        let attr = handle.getattr_cached(&filePath)?;
        if attr.is_directory {
            return Err(format!("Cannot read directory as file: {filePath}"));
        }

        let read_size = checked_vfs_read_size(attr.size, offset, length)?;
        if read_size == 0 {
            return Ok(Vec::new());
        }

        let data = handle.read(&filePath, offset, read_size)?;
        if data.len() > read_size {
            return Err(format!(
                "VFS backend returned too many bytes for {filePath}: requested {read_size}, received {}",
                data.len()
            ));
        }
        ensure_vfs_read_len(data.len(), read_size, &filePath)?;
        Ok(data)
    })
    .await
    .map_err(|e| format!("Task failed: {}", e))?
}

/// Export one default stream to a new file. Never interpret an evidence name as a host path.
#[tauri::command]
pub async fn vfs_export_file(
    container_path: String,
    file_path: String,
    destination: std::path::PathBuf,
    operation_id: String,
) -> Result<crate::common::vfs::export::ExportReceipt, String> {
    use crate::common::vfs::{export::export_verified, normalize_path};
    if !destination.is_absolute() || normalize_path(&file_path) != file_path {
        return Err("Expected absolute destination and canonical VFS path".into());
    }
    let flag = crate::services::export::register_vfs_export(&operation_id)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let handle = get_or_open_vfs(&container_path)?;
        let attr = handle.getattr_cached(&file_path)?;
        if attr.is_directory {
            return Err("Cannot export a directory as a file".into());
        }
        export_verified(
            &destination,
            attr.size,
            |offset, size| handle.read(&file_path, offset, size),
            || flag.load(std::sync::atomic::Ordering::Relaxed),
        )
    })
    .await;
    crate::services::export::finish_vfs_export(&operation_id);
    result.map_err(|e| format!("Export task failed: {e}"))?
}

/// Export the NTFS subtree and every named stream into a newly created directory.
#[tauri::command]
pub async fn vfs_export_ntfs_tree(
    container_path: String,
    root: String,
    destination: std::path::PathBuf,
    operation_id: String,
) -> Result<std::path::PathBuf, String> {
    if !destination.is_absolute() {
        return Err("Expected absolute export parent".into());
    }
    let flag = crate::services::export::register_vfs_export(&operation_id)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let handle = get_or_open_vfs(&container_path)?;
        let image: &dyn VirtualFileSystem = match &handle.inner {
            PooledVfsKind::Ewf(v) => v,
            PooledVfsKind::Raw(v) => v,
        };
        crate::common::vfs::export::export_ntfs_tree(image, &root, &destination, || {
            flag.load(std::sync::atomic::Ordering::Relaxed)
        })
    })
    .await;
    crate::services::export::finish_vfs_export(&operation_id);
    result.map_err(|e| format!("Export task failed: {e}"))?
}

#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "Preserve the existing flat IPC arguments when adding the optional project scope"
)]
pub async fn vfs_export_verified(
    window: tauri::Window,
    container_path: String,
    root: String,
    destination: std::path::PathBuf,
    operation_id: String,
    stream: Option<String>,
    progress: tauri::ipc::Channel<crate::common::vfs::export::ExportStatus>,
    project: Option<export_audit::Scope>,
) -> Result<export_audit::Confirmed, export_audit::Failure> {
    let flag = crate::services::export::register_vfs_export(&operation_id)
        .map_err(export_audit::Failure::Plain)?;
    let label = window.label().to_owned();
    let attempt = export_audit::Attempt {
        id: operation_id.clone(),
        container: container_path,
        root,
        parent: destination,
        stream,
        started: chrono::Utc::now().to_rfc3339(),
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        attempt.run(&label, project, |job, staged| {
            if !job.parent.is_absolute() {
                return Err("Expected absolute export parent".into());
            }
            let handle = get_or_open_vfs(&job.container)?;
            let image: &dyn VirtualFileSystem = match &handle.inner {
                PooledVfsKind::Ewf(v) => v,
                PooledVfsKind::Raw(v) => v,
            };
            job.extract(image, &flag, staged, |status| {
                let _ = progress.send(status.clone());
            })
        })
    })
    .await;
    crate::services::export::finish_vfs_export(&operation_id);
    result.map_err(|e| export_audit::Failure::Plain(format!("Export task failed: {e}")))?
}

#[tauri::command]
pub fn vfs_export_status(directory: std::path::PathBuf) -> Result<String, String> {
    if !directory.is_absolute()
        || !directory
            .file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with("core-export-"))
    {
        return Err("Invalid export directory".into());
    }
    // Only report markers. A crash may have published the manifest without
    // committing the case receipt. Never follow a replacement symlink.
    if !directory.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Ok("unknown".into());
    }
    match directory.join("manifest.partial").symlink_metadata() {
        Ok(_) => return Ok("incomplete".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Ok("unknown".into()),
    }
    if directory
        .join("manifest.jsonl")
        .symlink_metadata()
        .is_ok_and(|m| m.is_file())
    {
        return Ok("manifest".into());
    }
    Ok("unknown".into())
}

/// Close a VFS handle and remove it from the pool.
///
/// Call this when the user closes a container tab or unloads evidence.
#[tauri::command]
pub async fn vfs_close_container(
    #[allow(non_snake_case)] containerPath: String,
) -> Result<(), String> {
    let removed = VFS_POOL.write().remove(&containerPath).is_some();
    // Search and preview keep a second handle independent of the tree.
    crate::containers::invalidate_byte_sources_under(std::path::Path::new(&containerPath));
    debug!(
        "[vfs_close_container] {} (was_cached: {})",
        containerPath, removed
    );
    Ok(())
}

/// Clear all cached VFS handles. Used on project close or cache cleanup.
#[tauri::command]
pub async fn vfs_clear_pool() -> Result<usize, String> {
    Ok(clear_image_readers())
}

pub(super) fn clear_image_readers() -> usize {
    let mut pool = VFS_POOL.write();
    let count = pool.len();
    pool.clear();
    drop(pool);
    crate::containers::clear_byte_source_vfs_cache();
    debug!("[vfs_clear_pool] Cleared {} cached VFS handles", count);
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn export_restart_marker_is_not_a_fresh_verification() {
        let parent = tempfile::tempdir().unwrap();
        let output = parent.path().join("core-export-audit");
        std::fs::create_dir(&output).unwrap();
        assert_eq!(vfs_export_status(output.clone()).unwrap(), "unknown");
        let partial = output.join("manifest.partial");
        std::fs::write(&partial, b"unfinished").unwrap();
        assert_eq!(vfs_export_status(output.clone()).unwrap(), "incomplete");
        std::fs::write(output.join("manifest.jsonl"), b"{}").unwrap();
        assert_eq!(vfs_export_status(output.clone()).unwrap(), "incomplete");
        std::fs::remove_file(&partial).unwrap();
        assert_eq!(vfs_export_status(output.clone()).unwrap(), "manifest");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("missing", &partial).unwrap();
            assert_eq!(vfs_export_status(output.clone()).unwrap(), "incomplete");
            let alias = parent.path().join("core-export-symlink");
            std::os::unix::fs::symlink(&output, &alias).unwrap();
            assert_eq!(vfs_export_status(alias).unwrap(), "unknown");
        }
        assert!(vfs_export_status(parent.path().to_owned()).is_err());
    }

    #[test]
    fn ntfs_tree_roundtrip() {
        let fixture = tempfile::tempdir().unwrap();
        let (image, root, dest, expected) = if let Ok(image) = std::env::var("CORE_TREE_IMAGE") {
            (
                image,
                std::env::var("CORE_TREE_ROOT").unwrap(),
                std::path::PathBuf::from(std::env::var("CORE_TREE_DEST").unwrap()),
                std::env::var("CORE_TREE_EXPECT").unwrap(),
            )
        } else {
            // A real FAT partition must never be reported as a successful NTFS export.
            let [raw, _] = crate::test_fixtures::image_pair(fixture.path());
            let image = raw.to_str().unwrap().to_owned();
            let vfs = raw::vfs::RawVfs::open_with_physical_fallback(&image).unwrap();
            let (file, _) = find_first_seed_vfs_file(&vfs, "/", 0).unwrap();
            let root = file.rsplit_once('/').unwrap().0.to_owned();
            let dest = fixture.path().join("export");
            std::fs::create_dir(&dest).unwrap();
            (image, root, dest, "Missing NTFS metadata".into())
        };
        tauri::async_runtime::block_on(async {
            let result =
                vfs_export_ntfs_tree(image.clone(), root, dest.clone(), "fixture-tree".into())
                    .await;
            if expected == "ok" {
                let path = result.unwrap();
                assert!(path.join("manifest.jsonl").is_file());
                assert!(!path.join("manifest.partial").exists());
            } else {
                let error = result.unwrap_err();
                assert!(error.contains(&expected), "{error}");
                assert_eq!(std::fs::read_dir(dest).unwrap().count(), 0);
            }
            vfs_close_container(image).await.unwrap();
        });
    }

    #[test]
    fn verified_export_and_preview_roundtrip() {
        use sha2::{Digest, Sha256};
        let dir = tempfile::tempdir().unwrap();
        let (container, entry, expected, size) =
            if let Ok(image) = std::env::var("CORE_AUDIT_IMAGE") {
                (
                    image,
                    std::env::var("CORE_AUDIT_ENTRY").unwrap(),
                    std::env::var("CORE_AUDIT_SHA256").unwrap(),
                    std::env::var("CORE_AUDIT_SIZE")
                        .unwrap()
                        .parse::<u64>()
                        .unwrap(),
                )
            } else {
                let [_, ewf] = crate::test_fixtures::image_pair(dir.path());
                let image = ewf.to_str().unwrap().to_owned();
                let vfs = ewf::vfs::EwfVfs::open(&image).unwrap();
                let (entry, _) = find_first_seed_vfs_file(&vfs, "/", 0).unwrap();
                let bytes = crate::test_fixtures::SAMPLE;
                (
                    image,
                    entry,
                    hex::encode(Sha256::digest(bytes)),
                    bytes.len() as u64,
                )
            };
        let output = dir.path().join("output");
        tauri::async_runtime::block_on(async {
            let export = || {
                vfs_export_file(
                    container.clone(),
                    entry.clone(),
                    output.clone(),
                    "audit-entry".into(),
                )
            };
            let receipt = export().await.unwrap();
            assert_eq!(receipt.sha256, expected);
            assert_eq!(receipt.size, size);
            assert!(export().await.is_err());
            let digest = |p: &Path| format!("{:x}", Sha256::digest(std::fs::read(p).unwrap()));
            assert_eq!(digest(&output), expected);
            let preview = |n| {
                crate::commands::container_extract_entry_to_temp(
                    container.clone(),
                    entry.clone(),
                    n,
                    true,
                    false,
                    None,
                )
            };
            assert!(preview(size + 1).await.is_err());
            let path = preview(size).await.unwrap();
            assert_eq!(digest(Path::new(&path)), expected);
            std::fs::remove_file(path).unwrap();
            vfs_close_container(container.clone()).await.unwrap();
        });
    }

    #[test]
    fn checked_vfs_read_size_clamps_to_remaining_file_bytes() {
        assert_eq!(checked_vfs_read_size(100, 90, 64).unwrap(), 10);
    }

    #[test]
    fn checked_vfs_read_size_returns_zero_at_eof() {
        assert_eq!(checked_vfs_read_size(100, 100, 64).unwrap(), 0);
    }

    #[test]
    fn checked_vfs_read_size_rejects_offset_past_eof() {
        let err = checked_vfs_read_size(100, 150, 64).unwrap_err();
        assert!(err.contains("beyond EOF"));
    }

    #[test]
    fn checked_vfs_read_size_rejects_oversized_request() {
        let err = checked_vfs_read_size(100, 0, VFS_MAX_READ_BYTES + 1).unwrap_err();

        assert!(err.contains("VFS read request is too large"));
    }

    #[test]
    fn ensure_vfs_read_len_rejects_short_read() {
        let err = ensure_vfs_read_len(2, 3, "/file.bin").unwrap_err();

        assert!(err.contains("incomplete data"), "unexpected: {err}");
        assert!(err.contains("expected 3 bytes"), "unexpected: {err}");
        assert!(err.contains("received 2"), "unexpected: {err}");
    }

    #[test]
    fn checked_vfs_read_size_allows_limit() {
        assert_eq!(
            checked_vfs_read_size(u64::MAX, 0, VFS_MAX_READ_BYTES).unwrap(),
            VFS_MAX_READ_BYTES
        );
    }

    #[test]
    fn physical_vfs_partition_points_frontend_at_root() {
        let partition = physical_vfs_partition(4096);
        assert_eq!(partition.mount_name, "Physical Image");
        assert_eq!(partition.fs_type, "Raw sectors");
        assert_eq!(partition.size, 4096);
        assert_eq!(partition.root_path.as_deref(), Some("/"));
    }

    #[test]
    fn filesystem_partition_omits_root_path_when_serialized() {
        let partition = VfsPartitionInfo {
            number: 1,
            mount_name: "Partition1_NTFS".to_string(),
            fs_type: "NTFS".to_string(),
            size: 4096,
            start_offset: 0,
            root_path: None,
        };
        let json = serde_json::to_value(&partition).unwrap();

        assert!(json.get("rootPath").is_none());
    }

    #[test]
    fn evidence_close_releases_tree_and_search_readers_without_changing_image() {
        let dir = tempfile::tempdir().unwrap();
        let [_, image] = crate::test_fixtures::image_pair(dir.path());
        let path = image.to_str().unwrap().to_owned();
        let before = std::fs::read(&image).unwrap();
        let mount = tauri::async_runtime::block_on(vfs_mount_image(path.clone())).unwrap();
        assert_eq!(mount.partitions[0].start_offset, 1024 * 1024);
        let tree = get_or_open_vfs(&path).unwrap();
        let search = crate::containers::open_cached_ewf_vfs(&path, "/", "e01").unwrap();
        let weak_tree = Arc::downgrade(&tree);
        let weak_search = Arc::downgrade(&search);
        drop(tree);
        drop(search);
        tauri::async_runtime::block_on(vfs_close_container(path)).unwrap();
        assert!(weak_tree.upgrade().is_none());
        assert!(weak_search.upgrade().is_none());
        assert_eq!(std::fs::read(&image).unwrap(), before);
    }

    #[test]
    fn test_vfs_seed_images() {
        let dir = tempfile::tempdir().unwrap();
        let seeds = std::env::var_os("CORE_FFX_SEED_VFS_IMAGE_PATHS");
        if let Some(paths) = seeds {
            for path in std::env::split_paths(&paths) {
                smoke_seed_vfs_image(&path);
            }
            return;
        }

        let [raw, ewf] = crate::test_fixtures::image_pair(dir.path());
        for path in [&raw, &ewf] {
            assert_eq!(smoke_seed_vfs_image(path), crate::test_fixtures::SAMPLE);
        }

        // Check the physical view separately from the mounted filesystem.
        let image = ewf::vfs::EwfVfs::open_physical(ewf.to_str().unwrap()).unwrap();
        let entries = image.readdir("/").unwrap();
        assert_eq!(entries[0].name, "image.raw");
        let sector = image.read("/image.raw", 0, 512).unwrap();
        assert_eq!(sector, std::fs::read(raw).unwrap()[..512]);
    }

    fn smoke_seed_vfs_image(path: &Path) -> Vec<u8> {
        let path_str = path
            .to_str()
            .unwrap_or_else(|| panic!("seed VFS image path is not UTF-8: {}", path.display()));

        if ewf::is_ewf(path_str).unwrap_or(false) {
            let vfs = ewf::vfs::EwfVfs::open(path_str)
                .unwrap_or_else(|err| panic!("failed to open seed EWF image {path_str}: {err:?}"));
            assert_seed_vfs_lists_and_reads(&vfs, path_str)
        } else if raw::is_raw(path_str).unwrap_or(false) {
            let vfs = raw::vfs::RawVfs::open_with_physical_fallback(path_str)
                .unwrap_or_else(|err| panic!("failed to open seed raw image {path_str}: {err:?}"));
            assert_seed_vfs_lists_and_reads(&vfs, path_str)
        } else {
            panic!("unsupported seed VFS image type: {path_str}");
        }
    }

    fn assert_seed_vfs_lists_and_reads(vfs: &dyn VirtualFileSystem, label: &str) -> Vec<u8> {
        let root_entries = vfs
            .readdir("/")
            .unwrap_or_else(|err| panic!("failed to list VFS root for {label}: {err:?}"));
        assert!(
            !root_entries.is_empty(),
            "seed VFS root listing is empty for {label}"
        );

        let (file_path, read_size) = find_first_seed_vfs_file(vfs, "/", 0)
            .unwrap_or_else(|| panic!("no readable file found in seed VFS image {label}"));
        let data = vfs
            .read(&file_path, 0, read_size)
            .unwrap_or_else(|err| panic!("failed to read {file_path} in {label}: {err:?}"));

        assert_eq!(
            data.len(),
            read_size,
            "seed VFS read returned incomplete data for {file_path} in {label}"
        );
        data
    }

    fn find_first_seed_vfs_file(
        vfs: &dyn VirtualFileSystem,
        dir_path: &str,
        depth: usize,
    ) -> Option<(String, usize)> {
        if depth > 4 {
            return None;
        }

        let mut entries = vfs.readdir(dir_path).ok()?;
        entries.sort_by(|a, b| {
            b.is_directory
                .cmp(&a.is_directory)
                .then_with(|| a.name.cmp(&b.name))
        });

        for entry in entries.iter().filter(|entry| !entry.is_directory) {
            let file_path = join_seed_vfs_path(dir_path, &entry.name);
            let attr = vfs.getattr(&file_path).ok()?;
            if attr.size == 0 {
                continue;
            }
            let read_size = usize::try_from(attr.size.min(4096)).ok()?;
            return Some((file_path, read_size));
        }

        for entry in entries.iter().filter(|entry| entry.is_directory) {
            let child_path = join_seed_vfs_path(dir_path, &entry.name);
            if let Some(found) = find_first_seed_vfs_file(vfs, &child_path, depth + 1) {
                return Some(found);
            }
        }

        None
    }

    fn join_seed_vfs_path(parent: &str, name: &str) -> String {
        if parent == "/" {
            format!("/{name}")
        } else {
            format!("{parent}/{name}")
        }
    }
}
