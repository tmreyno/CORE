//! Shell-link FILETIMEs describe the target at the time the link metadata
//! was recorded. They must never be labeled as shortcut launch timestamps.
use super::*;
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
};

const LIMIT: usize = 512;
const LINK_LIMIT: usize = 2 * 1024 * 1024;
const SCOPE: &str="Shortcut times describe the target. They do not establish when a shortcut was opened. Shell ID lists and tracking blocks are omitted.";

fn link(data: &[u8], mut row: Record) -> Parsed<Record> {
    if data.len() > LINK_LIMIT {
        return Err(FAILED);
    }
    let fields = shortcuts::fields(data)?;
    let best = [
        "Local base path",
        "Relative path",
        "Environment target",
        "Common path suffix",
        "Description",
    ]
    .into_iter()
    .find_map(|label| {
        fields
            .iter()
            .find(|(k, v)| *k == label && !v.is_empty())
            .map(|(_, v)| v)
    });
    if let Some(path) = best {
        row.title = bound(
            path.trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(path),
            512,
        );
    }
    for (name, value) in fields {
        row.field(name, &value);
    }
    row.field(
        "Stored target size (low 32 bits)",
        &word(data, 52)?.to_string(),
    );
    row.field("Link flags", &format!("0x{:08X}", word(data, 20)?));
    row.time("Target modified", date_at(data, 44));
    row.time("Target accessed", date_at(data, 36));
    row.time("Target created", date_at(data, 28));
    Ok(row)
}

pub(super) fn single(data: &[u8]) -> Parsed<ArtifactView> {
    let mut view = ArtifactView::new("Windows shortcut", SCOPE);
    view.push(link(
        data,
        Record::new("lnk".into(), "Shortcut", "Shell link"),
    )?);
    Ok(view)
}

pub(super) fn custom(data: &[u8]) -> Parsed<ArtifactView> {
    let offsets = shortcuts::custom_offsets(data)?;
    let mut view = ArtifactView::new("Custom Jump List", SCOPE);
    view.truncated = offsets.len() > LIMIT;
    if offsets.is_empty() {
        view.notes
            .push("Windows manages this category. It contains no embedded shortcuts.");
    }
    for (i, &start) in offsets.iter().take(LIMIT).enumerate() {
        let end = offsets.get(i + 1).copied().unwrap_or(data.len());
        let mut row = Record::new(
            format!("custom-{start}"),
            "Embedded shortcut",
            &format!("Link at byte {start}"),
        );
        row.field("Byte offset", &start.to_string());
        match link(&data[start..end], row) {
            Ok(row) => {
                if !view.push(row) {
                    break;
                }
            }
            Err(_) => view.skipped += 1,
        }
    }
    Ok(view)
}

fn destinations(data: &[u8], view: &mut ArtifactView) -> Parsed<BTreeMap<usize, Record>> {
    let mut rows = BTreeMap::new();
    let version = word(data, 0)?;
    let count = word(data, 4)?;
    let len_at = match version {
        1 => 112,
        2..=4 => 128,
        _ => return Err("unsupported"),
    };
    let mut rest = data.get(32..).ok_or(FAILED)?;
    view.truncated |= count > LIMIT;
    for _ in 0..count.min(LIMIT) {
        let start = len_at + 2;
        let header = rest.get(..start).ok_or(FAILED)?;
        let chars = u16::from_le_bytes([header[len_at], header[len_at + 1]]) as usize;
        let end = start + 2 * chars;
        let path = wide(rest.get(start..end).ok_or(FAILED)?);
        let number = word(header, 88)?;
        let mut row = Record::new(
            format!("jump-{number:x}"),
            "Destination",
            &format!("DestList entry {number}"),
        );
        row.field("Destination", &path);
        if !path.is_empty() {
            row.title = bound(path.rsplit(['/', '\\']).next().unwrap_or(&path), 512);
        }
        let host = header[72..88].split(|&b| b == 0).next().unwrap_or_default();
        row.field("Host", &String::from_utf8_lossy(host));
        row.field(
            "Pinned",
            if word(header, 108)? == u32::MAX as usize {
                "No"
            } else {
                "Yes"
            },
        );
        row.time("Destination modified", date_at(header, 100));
        if rows.insert(number, row).is_some() {
            return Err(FAILED);
        }
        rest = rest
            .get(end + if version == 1 { 0 } else { 4 }..)
            .ok_or(FAILED)?;
    }
    Ok(rows)
}

pub(super) fn automatic(data: &[u8]) -> Parsed<ArtifactView> {
    let mut doc = cfb::CompoundFile::open(Cursor::new(data)).map_err(|_| FAILED)?;
    let mut view = ArtifactView::new("Automatic Jump List", SCOPE);
    let mut dest = BTreeMap::new();
    if doc.is_stream("/DestList") {
        let mut bytes = Vec::new();
        doc.open_stream("/DestList")
            .map_err(|_| FAILED)?
            .take(data.len() as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| FAILED)?;
        match destinations(&bytes, &mut view) {
            Ok(rows) => dest = rows,
            Err(_) => view
                .notes
                .push("DestList could not be decoded. Showing only embedded shortcuts."),
        }
    }
    let entries: Vec<_> = doc
        .read_root_storage()
        .filter(|e| e.is_stream())
        .filter_map(|e| {
            Some((
                usize::from_str_radix(e.name(), 16).ok()?,
                e.path().to_owned(),
            ))
        })
        .take(LIMIT + 1)
        .collect();
    view.truncated |= entries.len() > LIMIT;
    let mut budget = data.len();
    for (number, path) in entries.into_iter().take(LIMIT) {
        let mut row = dest.remove(&number).unwrap_or_else(|| {
            Record::new(
                format!("jump-{number:x}"),
                "Embedded shortcut",
                "No matching DestList entry",
            )
        });
        row.field("Shortcut stream", &format!("{number:x}"));
        let mut bytes = Vec::new();
        let decoded = doc.open_stream(path).ok().and_then(|stream| {
            let len = usize::try_from(stream.len()).ok()?;
            budget = budget.checked_sub(len)?;
            if len > LINK_LIMIT {
                return None;
            }
            stream.take(len as u64).read_to_end(&mut bytes).ok()?;
            if bytes.len() != len {
                return None;
            }
            link(&bytes, row.clone()).ok()
        });
        if let Some(decoded) = decoded {
            row = decoded;
        } else {
            view.skipped += 1;
            row.field("Shortcut status", "Could not read the embedded link");
        }
        if !view.push(row) {
            break;
        }
    }
    for mut row in dest.into_values() {
        row.field(
            "Shortcut status",
            "No matching link in the displayed streams",
        );
        if !view.push(row) {
            break;
        }
    }
    Ok(view)
}
