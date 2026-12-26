//! Bounded Office 97–2003 content extraction. Never index arbitrary printable
//! strings from OLE storage, unreferenced pieces, or embedded object streams.
use std::io::{Cursor, Read};

mod excel;
mod powerpoint;
mod word;

trait ReadSeek: Read + std::io::Seek {}
impl<T: Read + std::io::Seek> ReadSeek for T {}
type Ole<'a> = cfb::CompoundFile<Box<dyn ReadSeek + 'a>>;
type Parsed<T> = Result<T, &'static str>;
const FAILED: &str = "failed";
const MAX_SOURCE: usize = 10 * 1024 * 1024;
const MAX_TEXT: usize = 256 * 1024;

pub(super) fn extract(bytes: &[u8], ext: &str) -> (String, &'static str) {
    match parse(bytes, ext) {
        Ok(text) if text.trim().is_empty() => (String::new(), "empty_text"),
        // This does not cover embedded objects, images, or all document stories.
        Ok(text) => (text, "partial"),
        Err(reason) => (String::new(), reason),
    }
}

fn parse(bytes: &[u8], ext: &str) -> Parsed<String> {
    if bytes.len() > MAX_SOURCE {
        return Err("oversized");
    }
    parse_reader(Cursor::new(bytes), ext)
}

pub(super) fn parse_reader(reader: impl Read + std::io::Seek, ext: &str) -> Parsed<String> {
    let reader: Box<dyn ReadSeek + '_> = Box::new(reader);
    let mut ole = cfb::CompoundFile::open(reader).map_err(|_| FAILED)?;
    if ole.is_stream("/EncryptedPackage") || ole.is_stream("/EncryptionInfo") {
        return Err("encrypted");
    }
    match ext {
        "doc" | "dot" => word::text(&mut ole),
        "xls" | "xlt" => excel::text(&mut ole),
        "ppt" | "pps" | "pot" => powerpoint::text(&mut ole),
        _ => Err("unsupported"),
    }
}

fn stream(ole: &mut Ole<'_>, name: &str) -> Parsed<Vec<u8>> {
    let stream = ole.open_stream(name).map_err(|_| FAILED)?;
    let len = stream.len();
    if len > MAX_SOURCE as u64 {
        return Err("oversized");
    }
    let mut data = Vec::new();
    stream
        .take(len)
        .read_to_end(&mut data)
        .map_err(|_| FAILED)?;
    if data.len() as u64 != len {
        return Err(FAILED);
    }
    Ok(data)
}

fn take<'a>(bytes: &mut &'a [u8], n: usize) -> Parsed<&'a [u8]> {
    let (head, rest) = bytes.split_at_checked(n).ok_or(FAILED)?;
    *bytes = rest;
    Ok(head)
}

fn word_at(d: &[u8], pos: usize) -> Parsed<u16> {
    let pair = d.get(pos..).and_then(|s| s.first_chunk()).ok_or(FAILED)?;
    Ok(u16::from_le_bytes(*pair))
}

fn dword_at(d: &[u8], pos: usize) -> Parsed<u32> {
    let value = d.get(pos..).and_then(|s| s.first_chunk()).ok_or(FAILED)?;
    Ok(u32::from_le_bytes(*value))
}

fn unicode(input: &[u8]) -> impl Iterator<Item = char> + '_ {
    char::decode_utf16(
        input
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes),
    )
    .map(|ch| ch.unwrap_or(char::REPLACEMENT_CHARACTER))
}

fn push(out: &mut String, c: char) {
    if out.len() < MAX_TEXT {
        out.push(if c.is_control() { '\n' } else { c });
    }
}

#[cfg(test)]
mod tests;
