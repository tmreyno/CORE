//! Selected fields from Windows and SQLite artifacts. Restrict reads to live, framed
//! structures. These are leads for review, never evidence of execution by a user.
use super::indexer::{MAX_CONTENT_SIZE, MAX_STREAM_TEXT_BYTES};
use crate::common::{EvidenceByteSource, EvidenceSourceRef};
use std::io::{Cursor, Read};
use std::sync::Arc;

mod browser;
mod examination;
mod shortcuts;
mod sqlite_vfs;
mod stream;

pub use examination::ArtifactView;

/// Read one container entry on the blocking pool. Never reopen the evidence
/// path through a format-specific library or treat the entry as a host file.
#[cfg(feature = "mod-search")]
#[tauri::command]
pub async fn examine_artifact(
    container_path: String,
    entry_path: String,
    data_addr: Option<u64>,
    size: u64,
) -> Result<ArtifactView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let source = super::indexer::examination_source(&container_path, &entry_path, data_addr, size)?;
        let len = source.len().map_err(|e| format!("Cannot read artifact length. {e}"))?;
        if len == 0 {
            return Err("This file is empty.".into());
        }
        if size != 0 && len != size {
            return Err("The entry size changed. Rescan the evidence before continuing.".into());
        }
        let leaf = entry_path.rsplit(['/', '\\']).next().unwrap_or_default().to_ascii_lowercase();
        let ext = leaf.rsplit_once('.').map_or("", |(_, ext)| ext);
        let bounded = match source.source_ref() {
            EvidenceSourceRef::ContainerEntry { container_type, .. }
            | EvidenceSourceRef::VfsEntry { container_type: Some(container_type), .. } =>
                matches!(container_type.as_str(), "e01" | "raw" | "ad1"),
            EvidenceSourceRef::LocalFile { .. } => true,
            _ => false,
        };
        if bounded && supports(&leaf, ext) && streamable(ext) {
            return examination::inspect_stream(source, len, ext);
        }
        if len > 64 * 1024 * 1024 {
            return Err("The structured viewer supports files up to 64 MiB. Review the source file instead.".into());
        }
        let data = crate::common::read_range_fully(source.as_ref(),0,len as usize)
            .map_err(|e| format!("Cannot read this artifact. {e}"))?;
        examination::parse(&entry_path, &data)
    })
    .await
    .map_err(|_| "The artifact reader stopped before completing this file.".to_owned())?
}

type Parsed<T> = Result<T, &'static str>;
const FAILED: &str = "failed";

pub(super) fn supports(name: &str, ext: &str) -> bool {
    matches!(
        ext,
        "lnk"
            | "pf"
            | "evtx"
            | "automaticdestinations-ms"
            | "customdestinations-ms"
            | "db"
            | "sqlite"
            | "sqlite3"
    ) || (ext.is_empty()
        && ["History", "Cookies", "Web Data", "Favicons"]
            .iter()
            .any(|n| name.eq_ignore_ascii_case(n)))
}

pub(super) fn streamable(ext: &str) -> bool {
    matches!(ext, "evtx" | "db" | "sqlite" | "sqlite3" | "")
}

pub(super) fn extract_stream(
    source: Arc<dyn EvidenceByteSource>,
    size: u64,
    ext: &str,
) -> Result<(String, &'static str), String> {
    let result = stream::with_reader(source, size, |reader| match ext {
        "evtx" => events(reader),
        _ => browser::query(reader, browser::fields),
    })?;
    Ok(outcome(result))
}

pub(super) fn extract(bytes: &[u8], ext: &str) -> (String, &'static str) {
    let result = std::panic::catch_unwind(|| match ext {
        "lnk" => shortcuts::link(bytes),
        "pf" => prefetch(bytes),
        "evtx" => events(Cursor::new(bytes)),
        "automaticdestinations-ms" => jump_list(bytes),
        "customdestinations-ms" => shortcuts::custom(bytes),
        _ => browser::read(bytes),
    })
    .unwrap_or(Err(FAILED));
    outcome(result)
}

fn outcome(result: Parsed<String>) -> (String, &'static str) {
    match result {
        Ok(text) if text.trim().is_empty() => (String::new(), "empty_text"),
        Ok(text) => (text, "forensic"),
        Err(status) => (String::new(), status),
    }
}

fn word(data: &[u8], offset: usize) -> Parsed<usize> {
    let bytes = data
        .get(offset..)
        .and_then(|s| s.first_chunk::<4>())
        .ok_or(FAILED)?;
    Ok(u32::from_le_bytes(*bytes) as usize)
}

fn wide(data: &[u8]) -> String {
    char::decode_utf16(
        data.as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .take_while(|&u| u != 0),
    )
    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
    .collect()
}

fn prefetch_parts(data: &[u8]) -> Parsed<(&[u8], &[u8])> {
    if data.get(4..8) != Some(b"SCCA") || !matches!(word(data, 0)?, 17 | 23 | 26 | 30 | 31) {
        return Err("unsupported");
    }
    let data = data.get(..word(data, 12)?).ok_or(FAILED)?;
    let start = word(data, 100)?;
    let length = word(data, 104)?;
    if start < 108 || length % 2 != 0 {
        return Err(FAILED);
    }
    let table = data
        .get(start..)
        .and_then(|t| t.get(..length))
        .ok_or(FAILED)?;
    Ok((data, table))
}

fn prefetch_paths(table: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut offset = 0;
    table
        .as_chunks::<2>()
        .0
        .iter()
        .enumerate()
        .filter_map(move |(i, unit)| {
            if *unit != [0, 0] {
                return None;
            }
            let path = &table[offset..i * 2];
            offset = i * 2 + 2;
            (!path.is_empty()).then_some(path)
        })
}

fn prefetch(data: &[u8]) -> Parsed<String> {
    let (data, table) = prefetch_parts(data)?;
    let mut text = wide(&data[16..76]);
    for path in prefetch_paths(table) {
        text.push('\n');
        text.push_str(&wide(path));
        if text.len() >= MAX_CONTENT_SIZE {
            break;
        }
    }
    Ok(text)
}

fn jump_list(data: &[u8]) -> Parsed<String> {
    let mut doc = cfb::CompoundFile::open(Cursor::new(data)).map_err(|_| FAILED)?;
    // DestList is separate metadata. Only numbered streams contain shell links.
    let paths: Vec<_> = doc
        .read_root_storage()
        .filter(|e| e.is_stream() && u64::from_str_radix(e.name(), 16).is_ok())
        .take(512)
        .map(|e| e.path().to_owned())
        .collect();
    let mut text = String::new();
    let mut failed = false;
    let mut budget = data.len();
    for path in paths {
        let mut bytes = Vec::new();
        let stream = doc.open_stream(path).map_err(|_| FAILED)?;
        let len = usize::try_from(stream.len()).map_err(|_| FAILED)?;
        budget = budget.checked_sub(len).ok_or(FAILED)?;
        stream
            .take(len as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| FAILED)?;
        match shortcuts::link(&bytes) {
            Ok(s) => {
                text.push_str(&s);
                text.push('\n');
            }
            Err(_) => failed = true,
        }
        if text.len() >= MAX_CONTENT_SIZE {
            break;
        }
    }
    if failed && text.trim().is_empty() {
        Err(FAILED)
    } else {
        Ok(text)
    }
}

fn events(data: impl Read + std::io::Seek) -> Parsed<String> {
    use serde_json::Value;
    // Keep only field values, so searching for "computer" doesn't hit every
    // event file merely because the XML schema contains a Computer element.
    fn values(v: &Value, out: &mut String) {
        if out.len() >= MAX_STREAM_TEXT_BYTES {
            return;
        }
        match v {
            Value::Array(a) => a.iter().for_each(|v| values(v, out)),
            Value::Object(o) => o.values().for_each(|v| values(v, out)),
            Value::Null => (),
            Value::String(s) if s.len() > 8192 => (),
            _ => {
                if let Some(s) = v.as_str() {
                    out.push_str(s);
                } else {
                    out.push_str(&v.to_string());
                }
                out.push('\n');
            }
        }
    }
    let (mut parser, _) = stream::events(data, false)?;
    let mut output = String::new();
    let mut failed = false;
    for record in parser.records_json_value().take(4096) {
        match record {
            Ok(record) => values(&record.data, &mut output),
            Err(_) => failed = true,
        }
        if output.len() >= MAX_STREAM_TEXT_BYTES {
            break;
        }
    }
    if failed && output.trim().is_empty() {
        Err(FAILED)
    } else {
        Ok(output)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod stream_tests;
