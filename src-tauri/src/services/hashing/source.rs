// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Resolve file and container addresses, validate the request, then
//! read the same byte source for the digest and progress events.

use crate::common::{
    hash_byte_source_with_progress, EvidenceByteSource, EvidenceSourceError, EvidenceSourceRef,
    HashAlgorithm, LocalFileByteSource,
};
use crate::containers::{open_container_entry_source_with_options, ContainerEntrySourceOptions};

pub(crate) const MAX_HASH_SOURCE_FIELD_CHARS: usize = 4096;
pub(crate) const MAX_HASH_SOURCE_CONTAINER_TYPE_CHARS: usize = 128;
const MAX_HASH_SOURCE_ID_CHARS: usize = 16_384;

/// Hash input that can describe either a normal filesystem file or a file-like
/// entry inside a supported container.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HashSourceInput {
    /// Plain filesystem path. Used for local files and as a fallback source id.
    pub path: Option<String>,
    /// Container path for entries inside AD1, L01, archives, E01/RAW VFS views.
    pub container_path: Option<String>,
    /// Entry path inside the container, or a local file path when
    /// `container_type` is `"disk"`.
    pub entry_path: Option<String>,
    /// Path to a nested container inside `container_path`. When present, the
    /// `entry_path` is resolved inside this nested container.
    pub nested_archive_path: Option<String>,
    /// Container type identifier such as `"ad1"`, `"l01"`, `"zip"`, `"e01"`,
    /// `"raw"`, or `"disk"`.
    pub container_type: Option<String>,
    /// Optional known byte size. Avoids metadata reads for some container types.
    pub size: Option<u64>,
    /// AD1 zlib metadata/data address for direct entry reads when available.
    pub data_addr: Option<u64>,
    /// AD1 item header address. Preserved for source metadata and future engines.
    pub item_addr: Option<u64>,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HashSourceResult {
    pub source_ref: EvidenceSourceRef,
    pub source_id: String,
    pub path: Option<String>,
    pub container_path: Option<String>,
    pub entry_path: Option<String>,
    pub container_type: Option<String>,
    pub algorithm: String,
    pub hash: String,
    pub bytes_hashed: u64,
    pub duration_ms: u64,
    pub throughput_mbs: Option<f64>,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HashSourceProgress {
    pub source_id: String,
    pub current: u64,
    pub total: u64,
    pub percent: f64,
}

/// Check if a container type string represents an AD1 format
pub(crate) fn is_ad1_type(container_type: &str) -> bool {
    let container_type = container_type.trim().to_lowercase();
    container_type.contains("ad1")
}

#[derive(Clone, Debug)]
struct NestedArchiveEntryByteSource {
    container_path: String,
    nested_archive_path: String,
    entry_path: String,
    container_type: Option<String>,
    known_size: Option<u64>,
}

impl NestedArchiveEntryByteSource {
    fn new(
        container_path: String,
        nested_archive_path: String,
        entry_path: String,
        container_type: Option<String>,
        known_size: Option<u64>,
    ) -> Self {
        Self {
            container_path,
            nested_archive_path,
            entry_path,
            container_type,
            known_size,
        }
    }

    fn nested_entry_size(&self) -> Result<u64, EvidenceSourceError> {
        crate::archive::nested::nested_container_entry_size(
            &self.container_path,
            &self.nested_archive_path,
            &self.entry_path,
        )
        .map_err(|message| EvidenceSourceError::Container {
            source_id: self.source_ref().display_id(),
            message,
        })
    }

    fn read_nested_range(&self, offset: u64, size: usize) -> Result<Vec<u8>, EvidenceSourceError> {
        crate::archive::nested::read_nested_container_entry_range(
            &self.container_path,
            &self.nested_archive_path,
            &self.entry_path,
            offset,
            size,
        )
        .map_err(|message| EvidenceSourceError::Container {
            source_id: self.source_ref().display_id(),
            message,
        })
    }
}

impl EvidenceByteSource for NestedArchiveEntryByteSource {
    fn source_ref(&self) -> EvidenceSourceRef {
        EvidenceSourceRef::NestedContainerEntry {
            container_path: self.container_path.clone(),
            nested_container_path: self.nested_archive_path.clone(),
            entry_path: self.entry_path.clone(),
            container_type: self.container_type.clone(),
        }
    }

    fn len(&self) -> Result<u64, EvidenceSourceError> {
        if let Some(size) = self.known_size {
            return Ok(size);
        }
        self.nested_entry_size()
    }

    fn read_range(&self, offset: u64, size: usize) -> Result<Vec<u8>, EvidenceSourceError> {
        let total_size = self.len()?;
        let read_size =
            crate::common::bounded_read_size(&self.source_ref(), total_size, offset, size)?;
        if read_size == 0 {
            return Ok(Vec::new());
        }
        self.read_nested_range(offset, read_size)
    }
}

fn split_nested_entry_path(
    nested_archive_path: Option<&str>,
    entry_path: &str,
) -> Option<(String, String)> {
    if let Some(nested_archive_path) = nested_archive_path {
        if nested_archive_path.is_empty() || entry_path.is_empty() {
            return None;
        }
        return Some((nested_archive_path.to_string(), entry_path.to_string()));
    }

    let (nested, entry) = entry_path.split_once("::")?;
    if nested.is_empty() || entry.is_empty() {
        return None;
    }
    Some((nested.to_string(), entry.to_string()))
}

pub(crate) fn validate_hash_source_request(
    source: &HashSourceInput,
    algorithm: &str,
) -> Result<String, String> {
    validate_hash_source_field(source.path.as_deref(), "path", MAX_HASH_SOURCE_FIELD_CHARS)?;
    validate_hash_source_field(
        source.container_path.as_deref(),
        "containerPath",
        MAX_HASH_SOURCE_FIELD_CHARS,
    )?;
    validate_hash_source_field(
        source.entry_path.as_deref(),
        "entryPath",
        MAX_HASH_SOURCE_FIELD_CHARS,
    )?;
    validate_hash_source_field(
        source.nested_archive_path.as_deref(),
        "nestedArchivePath",
        MAX_HASH_SOURCE_FIELD_CHARS,
    )?;
    validate_hash_source_field(
        source.container_type.as_deref(),
        "containerType",
        MAX_HASH_SOURCE_CONTAINER_TYPE_CHARS,
    )?;

    let container_type = source
        .container_type
        .as_deref()
        .unwrap_or("disk")
        .trim()
        .to_lowercase();

    if container_type == "disk" {
        if source
            .entry_path
            .as_deref()
            .or(source.path.as_deref())
            .is_none()
        {
            return Err("Hash source requires a path or entryPath".to_string());
        }
    } else {
        if source
            .container_path
            .as_deref()
            .or(source.path.as_deref())
            .is_none()
        {
            return Err("Container hash source requires containerPath".to_string());
        }
        if source.entry_path.is_none() {
            return Err("Container hash source requires entryPath".to_string());
        }
    }

    if source.nested_archive_path.is_some() {
        let entry_path = source
            .entry_path
            .as_deref()
            .ok_or_else(|| "Nested hash source requires entryPath".to_string())?;
        if split_nested_entry_path(source.nested_archive_path.as_deref(), entry_path).is_none() {
            return Err(
                "Nested hash source requires non-empty nestedArchivePath and entryPath".to_string(),
            );
        }
    } else if let Some(entry_path) = source.entry_path.as_deref() {
        if entry_path.contains("::") && split_nested_entry_path(None, entry_path).is_none() {
            return Err(
                "Nested hash source compact entryPath must be '<nested>::<entry>'".to_string(),
            );
        }
    }

    let algorithm = algorithm
        .parse::<HashAlgorithm>()
        .map_err(|e| e.to_string())?;
    Ok(algorithm.name().to_string())
}

pub(crate) fn validate_hash_source_field(
    value: Option<&str>,
    field_name: &str,
    max_chars: usize,
) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    if value.trim().is_empty() {
        return Err(format!("Hash source {field_name} cannot be empty"));
    }
    if value.chars().count() > max_chars {
        return Err(format!(
            "Hash source {field_name} exceeds limit of {max_chars} characters"
        ));
    }
    Ok(())
}

fn bounded_hash_source_id(source_id: String) -> String {
    truncate_hash_source_text(source_id, MAX_HASH_SOURCE_ID_CHARS)
}

fn truncate_hash_source_text(value: String, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value;
    }
    value.chars().take(max_chars).collect()
}

pub(crate) fn open_hash_source(
    input: &HashSourceInput,
) -> Result<Box<dyn EvidenceByteSource>, String> {
    let container_type = input
        .container_type
        .as_deref()
        .unwrap_or("disk")
        .trim()
        .to_lowercase();

    if container_type == "disk" {
        let path = input
            .entry_path
            .as_deref()
            .or(input.path.as_deref())
            .ok_or_else(|| "Hash source requires a path or entryPath".to_string())?;
        return Ok(Box::new(LocalFileByteSource::new(path)));
    }

    let container_path = input
        .container_path
        .as_deref()
        .or(input.path.as_deref())
        .ok_or_else(|| "Container hash source requires containerPath".to_string())?;
    let entry_path = input
        .entry_path
        .as_deref()
        .ok_or_else(|| "Container hash source requires entryPath".to_string())?;

    if let Some((nested_archive_path, nested_entry_path)) =
        split_nested_entry_path(input.nested_archive_path.as_deref(), entry_path)
    {
        return Ok(Box::new(NestedArchiveEntryByteSource::new(
            container_path.to_string(),
            nested_archive_path,
            nested_entry_path,
            input.container_type.clone(),
            input.size,
        )));
    }

    open_container_entry_source_with_options(
        container_path,
        entry_path,
        &container_type,
        ContainerEntrySourceOptions {
            known_size: input.size,
            data_addr: input.data_addr,
        },
    )
    .map_err(|e| e.to_string())
}

fn hash_source_id(input: &HashSourceInput, source_ref: Option<&EvidenceSourceRef>) -> String {
    if let Some(source_ref) = source_ref {
        match source_ref {
            EvidenceSourceRef::LocalFile { path } => path.clone(),
            EvidenceSourceRef::ContainerEntry {
                container_path,
                entry_path,
                container_type,
            } => format!(
                "{container_type}:{container_path}:{entry_path}{}",
                hash_source_address_suffix(input, Some(container_type))
            ),
            EvidenceSourceRef::NestedContainerEntry {
                container_path,
                nested_container_path,
                entry_path,
                container_type,
            } => format!(
                "nested:{}:{container_path}:{nested_container_path}::{entry_path}",
                container_type.as_deref().unwrap_or("container")
            ),
            EvidenceSourceRef::VfsEntry {
                container_path,
                entry_path,
                container_type,
            } => format!(
                "vfs:{}:{container_path}:{entry_path}",
                container_type.as_deref().unwrap_or("container")
            ),
        }
    } else if let Some(path) = &input.path {
        path.clone()
    } else if let (Some(container), Some(entry)) = (&input.container_path, &input.entry_path) {
        bounded_hash_source_id(format!(
            "{}:{}{}",
            container,
            entry,
            hash_source_address_suffix(input, input.container_type.as_deref())
        ))
    } else {
        "unknown-source".to_string()
    }
}

fn hash_source_address_suffix(input: &HashSourceInput, container_type: Option<&str>) -> String {
    if !container_type.is_some_and(is_ad1_type) {
        return String::new();
    }

    match (input.item_addr, input.data_addr) {
        (Some(item_addr), Some(data_addr)) => {
            format!("#item=0x{item_addr:x};data=0x{data_addr:x}")
        }
        (Some(item_addr), None) => format!("#item=0x{item_addr:x}"),
        (None, Some(data_addr)) => format!("#data=0x{data_addr:x}"),
        (None, None) => String::new(),
    }
}

pub(crate) fn hash_source(
    source: HashSourceInput,
    canonical_algorithm: String,
    mut emit: impl FnMut(HashSourceProgress),
) -> Result<HashSourceResult, String> {
    let start_time = std::time::Instant::now();
    let byte_source = open_hash_source(&source)?;
    let source_ref = byte_source.source_ref();
    let source_id = bounded_hash_source_id(hash_source_id(&source, Some(&source_ref)));
    let total_size = byte_source.len().map_err(|e| e.to_string())?;

    let hash = hash_byte_source_with_progress(
        byte_source.as_ref(),
        &canonical_algorithm,
        |current, total| {
            let percent = if total > 0 {
                (current as f64 / total as f64 * 100.0).min(100.0)
            } else {
                100.0
            };
            emit(HashSourceProgress {
                source_id: source_id.clone(),
                current,
                total,
                percent,
            });
        },
    )
    .map_err(|e| e.to_string())?;

    let duration_ms = start_time.elapsed().as_millis() as u64;
    let throughput_mbs = if duration_ms > 0 && total_size > 0 {
        Some((total_size as f64 / (1024.0 * 1024.0)) / (duration_ms as f64 / 1000.0))
    } else {
        None
    };

    Ok(HashSourceResult {
        source_ref,
        source_id,
        path: source.path,
        container_path: source.container_path,
        entry_path: source.entry_path,
        container_type: source.container_type,
        algorithm: canonical_algorithm,
        hash,
        bytes_hashed: total_size,
        duration_ms,
        throughput_mbs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::hash_byte_source;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    fn write_temp_file(bytes: &[u8]) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(bytes).unwrap();
        file.flush().unwrap();
        file
    }

    fn zip_bytes(entry_path: &str, bytes: &[u8], method: CompressionMethod) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let options = SimpleFileOptions::default().compression_method(method);
            zip.start_file(entry_path, options).unwrap();
            zip.write_all(bytes).unwrap();
            zip.finish().unwrap();
        }
        cursor.into_inner()
    }

    fn write_zip_file(path: &std::path::Path, entry_path: &str, bytes: &[u8]) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(entry_path, options).unwrap();
        zip.write_all(bytes).unwrap();
        zip.finish().unwrap();
    }

    fn disk_hash_source(path: Option<String>, entry_path: Option<String>) -> HashSourceInput {
        HashSourceInput {
            path,
            container_path: None,
            entry_path,
            nested_archive_path: None,
            container_type: None,
            size: None,
            data_addr: None,
            item_addr: None,
        }
    }

    #[test]
    fn open_hash_source_reads_local_path() {
        let file = write_temp_file(b"source hash test");
        let input = disk_hash_source(Some(file.path().to_string_lossy().into_owned()), None);

        let source = open_hash_source(&input).unwrap();
        let hash = hash_byte_source(source.as_ref(), "sha256").unwrap();

        assert_eq!(
            hash,
            "0217d36ce769599b7e301a7c3f8f6a2a692d4da3ac36eddafcced83390851867"
        );
    }

    #[test]
    fn open_hash_source_accepts_disk_entry_path() {
        let file = write_temp_file(b"disk entry path");
        let mut input = disk_hash_source(None, Some(file.path().to_string_lossy().into_owned()));
        input.container_type = Some("disk".to_string());

        let source = open_hash_source(&input).unwrap();
        assert!(matches!(
            source.source_ref(),
            EvidenceSourceRef::LocalFile { .. }
        ));
    }

    #[test]
    fn open_hash_source_accepts_ad1_address_metadata() {
        let input = HashSourceInput {
            path: None,
            container_path: Some("/cases/evidence.ad1".to_string()),
            entry_path: Some("/Documents/file.txt".to_string()),
            nested_archive_path: None,
            container_type: Some("ad1".to_string()),
            size: Some(128),
            data_addr: Some(8192),
            item_addr: Some(4096),
        };

        let source = open_hash_source(&input).unwrap();

        assert_eq!(source.len().unwrap(), 128);
        assert_eq!(
            source.source_ref(),
            EvidenceSourceRef::ContainerEntry {
                container_path: "/cases/evidence.ad1".to_string(),
                entry_path: "/Documents/file.txt".to_string(),
                container_type: "ad1".to_string(),
            }
        );
    }

    #[test]
    fn open_hash_source_requires_container_entry_path() {
        let input = HashSourceInput {
            path: Some("/cases/evidence.ad1".to_string()),
            container_path: None,
            entry_path: None,
            nested_archive_path: None,
            container_type: Some("ad1".to_string()),
            size: None,
            data_addr: None,
            item_addr: None,
        };

        let err = match open_hash_source(&input) {
            Ok(_) => panic!("expected container source validation to fail"),
            Err(err) => err,
        };
        assert!(err.contains("entryPath"));
    }

    #[test]
    fn split_nested_entry_path_accepts_explicit_and_compact_forms() {
        assert_eq!(
            split_nested_entry_path(Some("inner.zip"), "nested/file.txt"),
            Some(("inner.zip".to_string(), "nested/file.txt".to_string()))
        );
        assert_eq!(
            split_nested_entry_path(None, "inner.zip::nested/file.txt"),
            Some(("inner.zip".to_string(), "nested/file.txt".to_string()))
        );
        assert_eq!(split_nested_entry_path(None, "plain/file.txt"), None);
    }

    #[test]
    fn split_nested_entry_path_rejects_empty_nested_parts() {
        assert_eq!(split_nested_entry_path(Some(""), "nested/file.txt"), None);
        assert_eq!(split_nested_entry_path(Some("inner.zip"), ""), None);
        assert_eq!(split_nested_entry_path(None, "::nested/file.txt"), None);
        assert_eq!(split_nested_entry_path(None, "inner.zip::"), None);
    }

    #[test]
    fn validate_hash_source_request_normalizes_algorithm() {
        let input = disk_hash_source(Some("/cases/evidence.bin".to_string()), None);

        let algorithm = validate_hash_source_request(&input, "sha-256").unwrap();

        assert_eq!(algorithm, "SHA-256");
    }

    #[test]
    fn validate_hash_source_request_rejects_unknown_algorithm() {
        let input = disk_hash_source(Some("/cases/evidence.bin".to_string()), None);

        let err = validate_hash_source_request(&input, "rot13").unwrap_err();

        assert!(err.contains("Unsupported hash algorithm"));
    }

    #[test]
    fn validate_hash_source_request_rejects_missing_disk_path() {
        let input = disk_hash_source(None, None);

        let err = validate_hash_source_request(&input, "sha256").unwrap_err();

        assert!(err.contains("requires a path or entryPath"));
    }

    #[test]
    fn validate_hash_source_request_rejects_empty_fields() {
        let input = disk_hash_source(Some(" ".to_string()), None);

        let err = validate_hash_source_request(&input, "sha256").unwrap_err();

        assert!(err.contains("path cannot be empty"));
    }

    #[test]
    fn validate_hash_source_request_rejects_oversized_path() {
        let input = disk_hash_source(Some("a".repeat(MAX_HASH_SOURCE_FIELD_CHARS + 1)), None);

        let err = validate_hash_source_request(&input, "sha256").unwrap_err();

        assert!(err.contains("path exceeds limit"));
    }

    #[test]
    fn validate_hash_source_request_rejects_missing_container_entry_path() {
        let input = HashSourceInput {
            path: Some("/cases/evidence.ad1".to_string()),
            container_path: None,
            entry_path: None,
            nested_archive_path: None,
            container_type: Some("ad1".to_string()),
            size: None,
            data_addr: None,
            item_addr: None,
        };

        let err = validate_hash_source_request(&input, "sha256").unwrap_err();

        assert!(err.contains("entryPath"));
    }

    #[test]
    fn validate_hash_source_request_rejects_invalid_compact_nested_path() {
        let input = HashSourceInput {
            path: None,
            container_path: Some("/cases/outer.zip".to_string()),
            entry_path: Some("inner.zip::".to_string()),
            nested_archive_path: None,
            container_type: Some("zip".to_string()),
            size: None,
            data_addr: None,
            item_addr: None,
        };

        let err = validate_hash_source_request(&input, "sha256").unwrap_err();

        assert!(err.contains("compact entryPath"));
    }

    #[test]
    fn truncate_hash_source_text_caps_character_count() {
        let value = format!("{}{}", "a".repeat(MAX_HASH_SOURCE_ID_CHARS), "tail");

        let truncated = truncate_hash_source_text(value, MAX_HASH_SOURCE_ID_CHARS);

        assert_eq!(truncated.chars().count(), MAX_HASH_SOURCE_ID_CHARS);
        assert!(!truncated.ends_with("tail"));
    }

    #[test]
    fn hash_source_id_includes_ad1_item_and_data_addresses() {
        let input = HashSourceInput {
            path: None,
            container_path: Some("/cases/evidence.ad1".to_string()),
            entry_path: Some("/Documents/file.txt".to_string()),
            nested_archive_path: None,
            container_type: Some("ad1".to_string()),
            size: Some(128),
            data_addr: Some(0x2000),
            item_addr: Some(0x1000),
        };
        let source_ref = EvidenceSourceRef::ContainerEntry {
            container_path: "/cases/evidence.ad1".to_string(),
            entry_path: "/Documents/file.txt".to_string(),
            container_type: "ad1".to_string(),
        };

        let source_id = hash_source_id(&input, Some(&source_ref));

        assert_eq!(
            source_id,
            "ad1:/cases/evidence.ad1:/Documents/file.txt#item=0x1000;data=0x2000"
        );
    }

    #[test]
    fn hash_source_id_omits_address_suffix_for_non_ad1_entries() {
        let input = HashSourceInput {
            path: None,
            container_path: Some("/cases/disk.E01".to_string()),
            entry_path: Some("/Documents/file.txt".to_string()),
            nested_archive_path: None,
            container_type: Some("e01".to_string()),
            size: Some(128),
            data_addr: Some(0x2000),
            item_addr: Some(0x1000),
        };
        let source_ref = EvidenceSourceRef::ContainerEntry {
            container_path: "/cases/disk.E01".to_string(),
            entry_path: "/Documents/file.txt".to_string(),
            container_type: "e01".to_string(),
        };

        let source_id = hash_source_id(&input, Some(&source_ref));

        assert_eq!(source_id, "e01:/cases/disk.E01:/Documents/file.txt");
    }

    #[test]
    fn hash_source_id_distinguishes_ad1_entries_with_same_path() {
        let first = HashSourceInput {
            path: None,
            container_path: Some("/cases/evidence.ad1".to_string()),
            entry_path: Some("/Documents/file.txt".to_string()),
            nested_archive_path: None,
            container_type: Some("ad1".to_string()),
            size: Some(128),
            data_addr: Some(0x2000),
            item_addr: Some(0x1000),
        };
        let mut second = first.clone();
        second.data_addr = Some(0x4000);
        second.item_addr = Some(0x3000);
        let source_ref = EvidenceSourceRef::ContainerEntry {
            container_path: "/cases/evidence.ad1".to_string(),
            entry_path: "/Documents/file.txt".to_string(),
            container_type: "ad1".to_string(),
        };

        let first_id = hash_source_id(&first, Some(&source_ref));
        let second_id = hash_source_id(&second, Some(&source_ref));

        assert_ne!(first_id, second_id);
        assert!(first_id.ends_with("#item=0x1000;data=0x2000"));
        assert!(second_id.ends_with("#item=0x3000;data=0x4000"));
    }

    #[test]
    fn open_hash_source_identifies_nested_archive_source_with_known_size() {
        let input = HashSourceInput {
            path: None,
            container_path: Some("/cases/outer.zip".to_string()),
            entry_path: Some("nested/file.txt".to_string()),
            nested_archive_path: Some("inner.zip".to_string()),
            container_type: Some("zip".to_string()),
            size: Some(42),
            data_addr: None,
            item_addr: None,
        };

        let source = open_hash_source(&input).unwrap();

        assert_eq!(source.len().unwrap(), 42);
        assert_eq!(
            source.source_ref(),
            EvidenceSourceRef::NestedContainerEntry {
                container_path: "/cases/outer.zip".to_string(),
                nested_container_path: "inner.zip".to_string(),
                entry_path: "nested/file.txt".to_string(),
                container_type: Some("zip".to_string()),
            }
        );
    }

    #[test]
    fn open_hash_source_reads_nested_archive_range() {
        crate::archive::nested::nested_container_clear_cache_for_tests();
        let tmp = tempfile::Builder::new().suffix(".zip").tempfile().unwrap();
        let inner_zip = zip_bytes("nested/file.txt", b"abcdef", CompressionMethod::Deflated);
        write_zip_file(tmp.path(), "inner.zip", &inner_zip);
        let input = HashSourceInput {
            path: None,
            container_path: Some(tmp.path().to_string_lossy().to_string()),
            entry_path: Some("nested/file.txt".to_string()),
            nested_archive_path: Some("inner.zip".to_string()),
            container_type: Some("zip".to_string()),
            size: None,
            data_addr: None,
            item_addr: None,
        };

        let source = open_hash_source(&input).unwrap();

        assert_eq!(source.len().unwrap(), 6);
        assert_eq!(source.read_range(2, 3).unwrap(), b"cde");
        assert!(source.read_range(6, 3).unwrap().is_empty());
    }
}
