// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use std::collections::HashMap;

const MAX_EFFECTIVE_BATCH_HASH_CONCURRENCY: usize = 64;

/// Storage classification for I/O scheduling in batch hash operations.
///
/// Hash verification is **I/O-bound** (reading from disk), not CPU-bound.
/// Different storage media have vastly different concurrent I/O characteristics.
/// The batch hasher detects each file's storage type and schedules accordingly:
///
/// | Class         | Default Concurrency | Rationale |
/// |---------------|---------------------|-------------------------------------------|
/// | NVMe/PCIe SSD | 6                   | High queue depth, no seek penalty |
/// | Internal SSD  | 3                   | SATA SSD, good parallelism |
/// | RAID Array    | 4                   | Multiple spindles, moderate parallelism |
/// | Internal HDD  | 1                   | Seek-limited; even 2 concurrent causes head thrashing |
/// | Removable     | 1                   | USB bus is typically the bottleneck |
/// | Network Share | 2                   | Latency-bound; moderate parallelism hides round-trips |
/// | Unknown       | 2                   | Conservative default when media type is undetectable |
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum StorageClass {
    NvmePcie,
    InternalSsd,
    RaidArray,
    InternalHdd,
    Removable,
    NetworkShare,
    Unknown,
}

impl StorageClass {
    /// Default concurrent hash I/O operations for this storage class.
    ///
    /// `Unknown` scales with available CPU cores (min 2, max 8) because when
    /// we cannot detect the storage class, a hardcoded low value like 2 is
    /// catastrophically slow on high-core-count machines (e.g., 28-core i9).
    fn default_concurrency(self) -> usize {
        match self {
            Self::NvmePcie => 6,
            Self::InternalSsd => 3,
            Self::RaidArray => 4,
            Self::InternalHdd => 1,
            Self::Removable => 1,
            Self::NetworkShare => 2,
            Self::Unknown => {
                // Scale with available cores: cores / 4, clamped to [2, 8].
                // On a 28-core machine this gives 7; on a 4-core laptop, 2.
                let cores = std::thread::available_parallelism()
                    .map(|p| p.get())
                    .unwrap_or(4);
                (cores / 4).clamp(2, 8)
            }
        }
    }

    /// Human-readable label for logging and progress events.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::NvmePcie => "NVMe/PCIe SSD",
            Self::InternalSsd => "Internal SSD",
            Self::RaidArray => "RAID Array",
            Self::InternalHdd => "Internal HDD",
            Self::Removable => "Removable",
            Self::NetworkShare => "Network Share",
            Self::Unknown => "Unknown",
        }
    }

    /// Key string for matching against user override map.
    fn key(self) -> &'static str {
        match self {
            Self::NvmePcie => "nvme",
            Self::InternalSsd => "ssd",
            Self::RaidArray => "raid",
            Self::InternalHdd => "hdd",
            Self::Removable => "removable",
            Self::NetworkShare => "network",
            Self::Unknown => "unknown",
        }
    }
}

pub(crate) fn is_valid_storage_override_key(key: &str) -> bool {
    matches!(
        key,
        "nvme" | "ssd" | "raid" | "hdd" | "removable" | "network" | "unknown"
    )
}

/// Resolve effective concurrency for a storage class, considering user overrides.
/// A user-set value of 0 means "use auto/default".
pub(crate) fn resolve_batch_hash_concurrency(
    class: StorageClass,
    overrides: &HashMap<String, usize>,
) -> usize {
    let concurrency = if let Some(&user_val) = overrides.get(class.key()) {
        if user_val > 0 {
            user_val
        } else {
            class.default_concurrency()
        }
    } else {
        class.default_concurrency()
    };

    concurrency.clamp(1, MAX_EFFECTIVE_BATCH_HASH_CONCURRENCY)
}

/// Classify the storage device backing a file path.
///
/// Detection priority:
/// 1. UNC/network paths (\\server\share or //server/share) → NetworkShare
/// 2. Longest-prefix mount point match against `sysinfo::Disks`:
///    - Removable media → Removable
///    - NVMe device name heuristic → NvmePcie
///    - RAID device heuristic (Linux /dev/md*) → RaidArray
///    - SSD → InternalSsd
///    - HDD → InternalHdd
/// 3. Windows drive letter fallback (e.g., `I:\` from `I:\path\to\file`) when
///    sysinfo disk enumeration fails — ensures per-drive semaphore grouping
///    even without storage class detection
/// 4. Unknown (no match) → Unknown
///
/// On Windows, all path comparisons are case-insensitive because Windows
/// drive letters and paths are case-insensitive (e.g., `I:\` == `i:\`).
#[allow(unused_assignments)]
pub(crate) fn classify_storage(path: &str, disks: &sysinfo::Disks) -> (StorageClass, String) {
    // ── Network path detection ──────────────────────────────────────
    if path.starts_with("\\\\")
        || path.starts_with("//")
        || path.starts_with("/Volumes/") && is_network_mount(path, disks)
    {
        let mount = extract_network_mount(path);
        return (StorageClass::NetworkShare, mount);
    }

    // ── Disk-based classification ───────────────────────────────────
    let mut best_mount = String::new();
    let mut best_kind = None;
    let mut best_removable = false;
    let mut best_name = String::new();
    #[allow(unused_variables, unused_assignments)]
    let mut best_fs = String::new();

    // On Windows, path comparison must be case-insensitive because drive
    // letters and directory names are case-insensitive. sysinfo may return
    // mount points like "C:\\" while the frontend passes paths like "c:\\".
    #[cfg(target_os = "windows")]
    let path_lower = path.to_lowercase();

    for d in disks.iter() {
        let mount = d.mount_point().to_string_lossy();

        #[cfg(target_os = "windows")]
        let matches = {
            let mount_lower = mount.to_lowercase();
            path_lower.starts_with(&mount_lower) && mount.len() > best_mount.len()
        };

        #[cfg(not(target_os = "windows"))]
        let matches = path.starts_with(mount.as_ref()) && mount.len() > best_mount.len();

        if matches {
            best_mount = mount.into_owned();
            best_kind = Some(d.kind());
            best_removable = d.is_removable();
            best_name = d.name().to_string_lossy().into_owned();
            best_fs = d.file_system().to_string_lossy().into_owned();
        }
    }

    let class = match (best_kind, best_removable) {
        (_, true) => StorageClass::Removable,
        (Some(sysinfo::DiskKind::SSD), false) => {
            // Heuristic: NVMe devices often have "nvme" in their device name
            if is_nvme_device(&best_name, &best_mount) {
                StorageClass::NvmePcie
            } else {
                StorageClass::InternalSsd
            }
        }
        (Some(sysinfo::DiskKind::HDD), false) => {
            // Heuristic: Linux software RAID devices are /dev/md*
            if is_raid_device(&best_name, &best_mount) {
                StorageClass::RaidArray
            } else {
                StorageClass::InternalHdd
            }
        }
        _ => {
            // Unknown disk kind — check for network filesystem types
            #[cfg(target_os = "linux")]
            {
                let fs_lower = best_fs.to_lowercase();
                if fs_lower == "cifs"
                    || fs_lower == "smb"
                    || fs_lower == "nfs"
                    || fs_lower == "nfs4"
                {
                    return (StorageClass::NetworkShare, best_mount);
                }
            }
            StorageClass::Unknown
        }
    };

    // ── Fallback: extract mount point even when class is Unknown ────
    // On Windows, if sysinfo returned no matching disk (disk_count=0 on
    // some Windows 11 builds), extract the drive letter so files on the
    // same drive still share a per-drive semaphore instead of all piling
    // into a single "unknown" semaphore.
    let mount = if best_mount.is_empty() {
        extract_drive_letter_mount(path).unwrap_or_else(|| "unknown".to_string())
    } else {
        best_mount
    };

    (class, mount)
}

/// Extract a Windows drive letter mount point from a path (e.g., `I:\...` → `I:\`).
/// Also handles paths like `D:path` (relative to drive). Returns None for
/// non-Windows-style paths (Unix paths, UNC paths).
fn extract_drive_letter_mount(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        // Normalize to uppercase drive letter + colon + backslash
        let letter = (bytes[0] as char).to_ascii_uppercase();
        Some(format!("{}:\\", letter))
    } else {
        None
    }
}

/// Check if a path is on a network mount (macOS /Volumes/ heuristic).
fn is_network_mount(path: &str, disks: &sysinfo::Disks) -> bool {
    for d in disks.iter() {
        let mount = d.mount_point().to_string_lossy();
        if path.starts_with(mount.as_ref()) {
            let fs = d.file_system().to_string_lossy().to_lowercase();
            if fs == "smbfs" || fs == "nfs" || fs == "afpfs" || fs == "cifs" {
                return true;
            }
        }
    }
    false
}

/// Extract a reasonable mount identifier from a network path.
fn extract_network_mount(path: &str) -> String {
    // UNC: \\server\share\... → \\server\share
    if path.starts_with("\\\\") || path.starts_with("//") {
        let sep = if path.starts_with("\\\\") { '\\' } else { '/' };
        let stripped = &path[2..];
        if let Some(slash_pos) = stripped.find(sep) {
            let after_server = &stripped[slash_pos + 1..];
            if let Some(next_slash) = after_server.find(sep) {
                return path[..2 + slash_pos + 1 + next_slash].to_string();
            }
        }
        return path.to_string();
    }
    // macOS /Volumes/ShareName → /Volumes/ShareName
    if let Some(rest) = path.strip_prefix("/Volumes/") {
        if let Some(pos) = rest.find('/') {
            return path[..("/Volumes/".len() + pos)].to_string();
        }
    }
    path.to_string()
}

/// Heuristic: detect NVMe devices by name or mount path.
fn is_nvme_device(device_name: &str, mount_path: &str) -> bool {
    let name_lower = device_name.to_lowercase();
    let mount_lower = mount_path.to_lowercase();
    name_lower.contains("nvme") || mount_lower.contains("nvme") || name_lower.contains("pcie")
}

/// Heuristic: detect RAID arrays by device name or mount path.
fn is_raid_device(device_name: &str, mount_path: &str) -> bool {
    let name_lower = device_name.to_lowercase();
    let mount_lower = mount_path.to_lowercase();
    // Linux software RAID: /dev/md0, /dev/md127, etc.
    name_lower.starts_with("md") || name_lower.contains("raid") || mount_lower.contains("/dev/md")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_batch_hash_concurrency_clamps_effective_value() {
        let mut overrides = HashMap::new();
        overrides.insert("ssd".to_string(), MAX_EFFECTIVE_BATCH_HASH_CONCURRENCY + 10);

        assert_eq!(
            resolve_batch_hash_concurrency(StorageClass::InternalSsd, &overrides),
            MAX_EFFECTIVE_BATCH_HASH_CONCURRENCY
        );
    }

    #[test]
    fn resolve_batch_hash_concurrency_treats_zero_as_default() {
        let mut overrides = HashMap::new();
        overrides.insert("hdd".to_string(), 0);

        assert_eq!(
            resolve_batch_hash_concurrency(StorageClass::InternalHdd, &overrides),
            StorageClass::InternalHdd.default_concurrency()
        );
    }
}
