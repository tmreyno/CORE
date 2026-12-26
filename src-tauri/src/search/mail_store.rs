//! Bounded, read-only MAPI search. A hit identifies the containing file.
//! Attachments, RTF-only bodies and some property representations are omitted,
//! so even a successful extraction must retain partial coverage.

use crate::common::{read_range_fully, EvidenceByteSource};
#[cfg(test)]
use std::io::Cursor;

mod examination;
mod outlook;
#[cfg(test)]
mod tests;
mod unicode4k;
pub use examination::MailExamination;
use examination::Message;

const MAX_STORE: u64 = 64 * 1024 * 1024;
const MAX_TEXT: usize = 256 * 1024;
const MAX_MESSAGES: usize = 4096;
const MAX_FOLDERS: usize = 1024;
const SUBJECT: u16 = 0x0037;
const BODY: u16 = 0x1000;
const HTML: u16 = 0x1013;
// Subject, sender and representing addresses, display recipients, body.
const TAGS: &[u16] = &[
    SUBJECT, 0x0c1a, 0x0c1f, 0x0065, 0x5d01, 0x0e04, 0x0e03, 0x0e02, BODY, HTML,
];

pub(super) fn extract(
    source: &dyn EvidenceByteSource,
    size: u64,
    ext: &str,
) -> Result<(String, &'static str), String> {
    if size > MAX_STORE {
        return Ok((String::new(), "oversized"));
    }
    let data = read_range_fully(source, 0, size as usize).map_err(|e| e.to_string())?;
    Ok(std::panic::catch_unwind(move || parse(data, ext))
        .unwrap_or_else(|_| (String::new(), "failed")))
}

#[tauri::command]
pub async fn examine_mail(
    container_path: String,
    entry_path: String,
    data_addr: Option<u64>,
    size: u64,
) -> Result<MailExamination, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let source =
            super::indexer::examination_source(&container_path, &entry_path, data_addr, size)?;
        let ext = entry_path
            .rsplit_once('.')
            .map(|(_, s)| s.to_ascii_lowercase())
            .unwrap_or_default();
        inspect_source(source.as_ref(), &ext)
    })
    .await
    .map_err(|e| format!("Could not finish mail examination ({e})"))?
}

fn inspect_source(source: &dyn EvidenceByteSource, ext: &str) -> Result<MailExamination, String> {
    let limit = match ext {
        "pst" | "ost" | "msg" => MAX_STORE,
        "mbox" | "eml" => 10 * 1024 * 1024,
        _ => return Err("Choose an Outlook, EML or mbox file.".into()),
    };
    let len = source.len().map_err(|e| e.to_string())?;
    if len > limit {
        return Err(format!(
            "This file exceeds the {} MiB mail examination limit.",
            limit >> 20
        ));
    }
    if len == 0 {
        return Err("This mail file is empty.".into());
    }
    let data = read_range_fully(source, 0, len as usize).map_err(|e| e.to_string())?;
    std::panic::catch_unwind(move || inspect_data(data, ext))
        .map_err(|_| "The mail reader could not decode this file.".to_string())?
}

fn inspect_data(data: Vec<u8>, ext: &str) -> Result<MailExamination, String> {
    let mut review = MailExamination::default();
    if matches!(ext, "eml" | "mbox") {
        examination::mime(&data, ext == "mbox", &mut review);
    } else {
        let result = read_mapi(data, ext, &mut Output::View(&mut review));
        if let Err(reason) = result {
            if review.messages.is_empty() {
                return Err(match reason{
                    "encrypted"=>"Encrypted Outlook stores cannot be examined here.",
                    "unsupported"=>"This Outlook format is unsupported. Choose a Unicode v23 PST, unencrypted v36 store or Outlook MSG.",
                    _=>"Could not decode Outlook records. Check the original file and image segments.",
                }.into());
            }
            review.truncated = true;
        }
    }
    Ok(review)
}

// Index and review follow the same field and node references, with different
// output budgets. Examining a file never mutates or depends on its text index.
enum Output<'a> {
    Index(&'a mut String),
    View(&'a mut MailExamination),
}
impl Output<'_> {
    fn full(&self) -> bool {
        match self {
            Self::Index(text) => text.len() >= MAX_TEXT,
            Self::View(review) => review.full(),
        }
    }
    fn skipped(&mut self) {
        if let Self::View(review) = self {
            review.skipped += 1;
        }
    }
    fn truncate(&mut self) {
        if let Self::View(review) = self {
            review.truncated = true;
        }
    }
}

fn parse(data: Vec<u8>, ext: &str) -> (String, &'static str) {
    let mut text = String::new();
    let result = read_mapi(data, ext, &mut Output::Index(&mut text));
    let status = if !text.is_empty() {
        "partial"
    } else {
        result.err().unwrap_or("empty_text")
    };
    (text, status)
}

fn read_mapi(data: Vec<u8>, ext: &str, out: &mut Output<'_>) -> Result<(), &'static str> {
    let result = if ext == "msg" {
        if !data.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]) {
            return Err("unsupported");
        }
        outlook::msg(data, out)
    } else if !data.starts_with(b"!BDN") || !matches!(data.get(8..10), Some(b"SO" | b"SM")) {
        return Err("unsupported");
    } else {
        match data.get(10..12) {
            Some([36, 0]) if data.get(513).is_some_and(|&c| c != 0) => return Err("encrypted"),
            Some([36, 0]) => unicode4k::extract(&data, out),
            // The v23 reader supports the PST client signature and version only.
            Some([23, 0]) if data.get(8..14) == Some(b"SM\x17\0\x13\0") => outlook::pst(data, out),
            _ => return Err("unsupported"),
        }
    };
    result.ok_or("failed")
}

fn decode(kind: u16, data: &[u8]) -> Option<String> {
    use mail_parser::decoders::charsets::{single_byte::decoder_cp1252, utf::decoder_utf16};
    let bytes = &data[..data.len().min(MAX_TEXT)];
    match kind {
        0x1f => Some(decoder_utf16(bytes)),
        0x102 if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) => {
            Some(decoder_utf16(bytes))
        }
        // String8 and binary HTML can carry legacy code pages.
        0x1e | 0x102 => Some(
            std::str::from_utf8(bytes)
                .map(str::to_owned)
                .unwrap_or_else(|_| decoder_cp1252(bytes)),
        ),
        _ => None,
    }
}

fn normalize(id: u16, value: &str) -> Option<std::borrow::Cow<'_, str>> {
    // PidTagSubject can begin with a control marker and a prefix count.
    let value = if id == SUBJECT && value.starts_with('\u{1}') {
        let mut chars = value.chars();
        chars.nth(1);
        chars.as_str()
    } else {
        value
    };
    let value = value.trim_matches('\0').trim();
    if id == HTML {
        let converted = mail_parser::decoders::html::html_to_text(value);
        let text = converted.trim();
        return (!text.is_empty()).then(|| std::borrow::Cow::Owned(text.to_owned()));
    }
    (!value.is_empty()).then_some(std::borrow::Cow::Borrowed(value))
}

// Keep the same field order in MSG, PST and OST results. Prefer plain text.
fn append_message(text: &mut String, mut field: impl FnMut(u16) -> Option<String>) {
    for &id in TAGS {
        if text.len() >= MAX_TEXT {
            break;
        }
        let Some(value) = field(id) else {
            continue;
        };
        let Some(value) = normalize(id, &value) else {
            continue;
        };
        let limit = (MAX_TEXT - text.len()).min(value.len());
        text.push_str(&value[..value.floor_char_boundary(limit)]);
        if text.len() < MAX_TEXT {
            text.push('\n');
        }
        if id == BODY {
            break;
        }
    }
    if !text.is_empty() && text.len() < MAX_TEXT && !text.ends_with("\n\n") {
        text.push('\n');
    }
}
