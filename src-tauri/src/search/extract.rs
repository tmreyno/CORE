//! Search text and the limits of what was decoded, independent of artifact metadata.
//! Structured documents remain partial: embedded objects, attachments and OCR are
//! outside these extractors. Caller applies the final per-document index cap.
use crate::text_encoding::inferred_utf16_le;
use std::io::{Cursor, Read};

use crate::common::magic::{detect_file_type, FileCategory};

type Outcome = (String, &'static str);
const SOURCE_LIMIT: usize = 10 * 1024 * 1024;

fn no_text(reason: &'static str) -> Outcome {
    (String::new(), reason)
}

/// Only plain formats are safe to decode from a prefix. Keep structured
/// parsers (including binary plists) on the complete, size-limited path.
pub(super) fn is_plain_text(filename: &str, ext: &str, category: &str) -> bool {
    (matches!(category, "text" | "markup" | "code" | "config") && ext != "plist")
        || matches!(
            ext,
            "csv"
                | "tsv"
                | "inf"
                | "manifest"
                | "man"
                | "mum"
                | "xrm-ms"
                | "admx"
                | "adml"
                | "wer"
                | "fx"
                | "config"
                | "url"
                | "cmd"
                | "psm1"
                | "psd1"
                | "jsonl"
                | "ndjson"
                | "properties"
                | "xsd"
                | "xsl"
                | "xslt"
        )
        || (ext.is_empty()
            && [
                "readme",
                "license",
                "changelog",
                "makefile",
                "hosts",
                ".env",
                "machine-info",
                "os-release",
            ]
            .iter()
            .any(|name| filename.eq_ignore_ascii_case(name)))
}

pub(super) fn extract(bytes: &[u8], ext: &str, category: &str) -> Outcome {
    if bytes.is_empty() {
        return no_text("empty_text");
    }
    if bytes.len() > SOURCE_LIMIT {
        return no_text("partial");
    }
    // Third-party parsers can panic on malformed input. Never publish a successful
    // extraction when the parser aborted.
    std::panic::catch_unwind(|| decode(bytes, ext, category)).unwrap_or_else(|_| no_text("failed"))
}

pub(super) fn legacy_format(ext: &str) -> bool {
    matches!(ext, "doc" | "dot" | "xls" | "xlt" | "ppt" | "pps" | "pot")
}

fn decode(bytes: &[u8], ext: &str, category: &str) -> Outcome {
    // Windows ReadyBoot traces share the .fx suffix with text shader source.
    if ext == "fx" && bytes.starts_with(b"xFcE") {
        return no_text("unsupported");
    }
    // Templates and renamed OOXML files often retain 97–2003 suffixes.
    // Choose the decoder by structure, and retain the source file's name.
    let cfb = bytes.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1");
    if legacy_format(ext) {
        let (text, status) = if cfb {
            super::legacy::extract(bytes, ext)
        } else if bytes.starts_with(b"PK\x03\x04") {
            let format = match ext {
                "doc" | "dot" => "docx",
                "xls" | "xlt" => "xlsx",
                _ => "pptx",
            };
            office(bytes, format)
        } else if matches!(ext, "doc" | "dot") && bytes.starts_with(br"{\rtf") {
            rtf(bytes)
        } else {
            return no_text("unsupported");
        };
        return if text.trim().is_empty() {
            (text, status)
        } else {
            (text, "legacy")
        };
    }
    if super::ocr::supports(ext) && ext != "pdf" {
        return super::ocr::extract(bytes, ext);
    }
    if is_plain_text("", ext, category) {
        return plain(bytes);
    }
    if cfb {
        return match cfb::CompoundFile::open(Cursor::new(bytes)) {
            Ok(doc) if doc.is_stream("/EncryptedPackage") => no_text("encrypted"),
            Ok(_) => no_text("unsupported"),
            Err(_) => no_text("failed"),
        };
    }
    match ext {
        "docx" | "pptx" | "xlsx" | "zip" => office(bytes, ext),
        "pdf" => pdf(bytes),
        "rtf" => rtf(bytes),
        "eml" | "mbox" => email(bytes, ext),
        "plist" => match plist::from_bytes::<plist::Value>(bytes) {
            Ok(value) => (format!("{value:?}"), "partial"),
            Err(_) => no_text("failed"),
        },
        _ => no_text("unsupported"),
    }
}

fn plain(bytes: &[u8]) -> Outcome {
    if bytes.starts_with(&[0xff, 0xfe, 0, 0]) || bytes.starts_with(&[0, 0, 0xfe, 0xff]) {
        return no_text("unsupported");
    }
    // Honor explicit BOMs first. FF FE also matches the MPEG sync heuristic.
    // Otherwise reject binary signatures even when the extension suggests text.
    let utf16 = match bytes {
        [0xff, 0xfe, data @ ..] => Some((data, true, false)),
        [0xfe, 0xff, data @ ..] => Some((data, false, false)),
        [0xef, 0xbb, 0xbf, ..] => None,
        _ => {
            if detect_file_type(&bytes[..bytes.len().min(4096)]).is_some_and(|kind| {
                !matches!(kind.category, FileCategory::Text | FileCategory::Unknown)
            }) {
                return no_text("unsupported");
            }
            inferred_utf16_le(bytes).map(|little| (bytes, little, true))
        }
    };
    let (text, partial) = if let Some((data, little, inferred)) = utf16 {
        let mut output = String::new();
        let mut incomplete = inferred || data.len() % 2 != 0;
        for unit in char::decode_utf16(data.as_chunks::<2>().0.iter().map(|&pair| {
            if little {
                u16::from_le_bytes(pair)
            } else {
                u16::from_be_bytes(pair)
            }
        })) {
            output.push(unit.unwrap_or_else(|_| {
                incomplete = true;
                char::REPLACEMENT_CHARACTER
            }));
        }
        (output, incomplete)
    } else {
        let raw = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
        let decoded = String::from_utf8_lossy(raw);
        let lossy = matches!(decoded, std::borrow::Cow::Owned(_));
        (decoded.into_owned(), lossy)
    };
    if text.trim().is_empty() && !partial {
        return no_text("empty_text");
    }
    let invalid =
        |c: char| c == char::REPLACEMENT_CHARACTER || (c.is_control() && !c.is_whitespace());
    let mut count = 0;
    let mut bad = 0;
    for c in text.chars().take(4096) {
        count += 1;
        bad += usize::from(invalid(c));
    }
    if count >= 8 && bad * 10 > count {
        return no_text("unsupported");
    }
    let suspect = partial || bad > 0 || text.chars().skip(count).any(invalid);
    (text, if suspect { "partial" } else { "extracted" })
}

fn pdf(bytes: &[u8]) -> Outcome {
    let Ok(doc) = lopdf::Document::load_mem(bytes) else {
        return no_text("failed");
    };
    if doc.trailer.has(b"Encrypt") {
        return no_text("encrypted");
    }
    if doc.get_pages().is_empty() {
        return no_text("failed");
    }
    let mut text = String::new();
    let result = pdf_extract::output_doc(&doc, &mut pdf_extract::PlainTextOutput::new(&mut text));
    if text.trim().is_empty() {
        let recognized = super::ocr::extract(bytes, "pdf");
        if result.is_err() && matches!(recognized.1, "ocr_empty" | "ocr_unavailable") {
            no_text("failed")
        } else {
            recognized
        }
    } else {
        (text, "partial")
    }
}

fn email(bytes: &[u8], ext: &str) -> Outcome {
    let mut text = String::new();
    let mut parsed = false;
    let mut append = |data: &[u8]| {
        let Some(msg) = mail_parser::MessageParser::default().parse(data) else {
            return;
        };
        parsed = true;
        if let Some(subject) = msg.subject() {
            text.push_str(subject);
            text.push('\n');
        }
        if let Some(from) = msg.from() {
            text.push_str(&format!("{from:?}\n"));
        }
        for i in 0..msg.text_body_count().max(1) {
            if let Some(body) = msg.body_text(i) {
                text.push_str(&body);
                text.push('\n');
            }
        }
    };
    if ext == "mbox" {
        let mut start = 0;
        let mut offset = 0;
        for line in bytes.split_inclusive(|b| *b == b'\n') {
            if line.starts_with(b"From ") {
                if offset > start {
                    append(&bytes[start..offset]);
                }
                start = offset + line.len();
            }
            offset += line.len();
        }
        if start < bytes.len() {
            append(&bytes[start..]);
        }
    } else {
        append(bytes);
    }
    if !parsed {
        no_text("failed")
    } else if text.trim().is_empty() {
        no_text("empty_text")
    } else {
        (text, "partial")
    }
}

fn rtf(bytes: &[u8]) -> Outcome {
    match rtf_body(bytes) {
        None => no_text("failed"),
        Some(text) if text.trim().is_empty() => no_text("empty_text"),
        Some(text) => (text, "partial"),
    }
}

// RTF hex escapes represent bytes, not individual characters. Decode a whole
// run under its font's charset so adjacent escapes can form a multibyte glyph.
fn rtf_run(bytes: &[u8], page: i32) -> String {
    use mail_parser::decoders::charsets::{multi_byte::*, single_byte::*, DecoderFnc};
    let decode: DecoderFnc = match page {
        932 => decoder_shift_jis,
        936 => decoder_gbk,
        949 => decoder_euc_kr,
        950 => decoder_big5,
        1250 => decoder_cp1250,
        1251 => decoder_cp1251,
        1252 => decoder_cp1252,
        1253 => decoder_cp1253,
        1254 => decoder_cp1254,
        1255 => decoder_cp1255,
        1256 => decoder_cp1256,
        1257 => decoder_cp1257,
        1258 => decoder_cp1258,
        _ => return String::from_utf8_lossy(bytes).into_owned(),
    };
    decode(bytes)
}

fn rtf_body(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(br"{\rtf") || !bytes.get(5)?.is_ascii_digit() {
        return None;
    }
    #[derive(Clone, Copy)]
    struct Group {
        skip: bool,
        fonts: bool,
        font: i32,
        uc: u8,
    }
    let mut group = Group {
        skip: false,
        fonts: false,
        font: 0,
        uc: 1,
    };
    let mut stack = Vec::new();
    let mut pages = std::collections::HashMap::new();
    let mut ansi = 1252;
    let mut fallback = 0;
    let mut text = String::new();
    let mut run = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let ch = bytes[at];
        at += 1;
        // Accumulate adjacent literals and hex escapes, dropping ANSI fallback
        // bytes already represented by a Unicode control.
        let literal = match ch {
            b'\r' | b'\n' => continue,
            0 | 0x1a => return None,
            b'{' | b'}' => None,
            b'\\' if bytes.get(at) == Some(&b'\'') => {
                let hex = bytes.get(at + 1..at + 3)?;
                at += 3;
                let high = (hex[0] as char).to_digit(16)?;
                let low = (hex[1] as char).to_digit(16)?;
                Some((high * 16 + low) as u8)
            }
            b'\\' if matches!(bytes.get(at)?, b'\\' | b'{' | b'}') => {
                at += 1;
                Some(bytes[at - 1])
            }
            b'\\' => None,
            byte => Some(byte),
        };
        if let Some(byte) = literal {
            if fallback > 0 {
                fallback -= 1;
            } else if !group.skip {
                run.push(byte);
            }
            continue;
        }
        if !run.is_empty() {
            if run.is_ascii() {
                text.push_str(std::str::from_utf8(&run).ok()?);
            } else {
                text.push_str(&rtf_run(&run, *pages.get(&group.font).unwrap_or(&ansi)));
            }
            run.clear();
        }
        fallback = 0;
        match ch {
            b'{' => {
                if stack.len() == 256 {
                    return None;
                }
                stack.push(group);
                continue;
            }
            b'}' => {
                group = stack.pop()?;
                if stack.is_empty() {
                    // Windows writers sometimes append NUL and DOS EOF after
                    // the root group. Never ignore a second group or payload.
                    return bytes[at..]
                        .iter()
                        .all(|b| b.is_ascii_whitespace() || matches!(b, 0 | 0x1a))
                        .then_some(text);
                }
                continue;
            }
            _ => {}
        }
        if !bytes[at].is_ascii_alphabetic() {
            match bytes[at] {
                b'*' => group.skip = true,
                b'~' if !group.skip => text.push(' '),
                _ => {}
            }
            at += 1;
            continue;
        }
        let start = at;
        while bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
            at += 1;
        }
        let word = &bytes[start..at];
        let start = at;
        at += usize::from(bytes.get(at) == Some(&b'-'));
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
        let n = std::str::from_utf8(&bytes[start..at])
            .ok()?
            .parse::<i32>()
            .ok();
        at += usize::from(bytes.get(at) == Some(&b' '));
        match word {
            // Binary payloads may contain arbitrary bytes, including braces.
            b"bin" => {
                let size = usize::try_from(n?).ok()?;
                if size > bytes.len() - at {
                    return None;
                }
                at += size;
            }
            b"fonttbl" => {
                group.skip = true;
                group.fonts = true;
            }
            b"stylesheet" | b"colortbl" | b"info" | b"pict" | b"object" | b"objdata"
            | b"fldinst" => group.skip = true,
            b"f" if group.fonts || !group.skip => group.font = n?,
            b"fcharset" if group.fonts && pages.len() < 4096 => {
                let page = match n? {
                    128 => 932,
                    129 => 949,
                    134 => 936,
                    136 => 950,
                    161 => 1253,
                    162 => 1254,
                    177 => 1255,
                    178 => 1256,
                    186 => 1257,
                    204 => 1251,
                    238 => 1250,
                    _ => ansi,
                };
                pages.insert(group.font, page);
            }
            _ if group.skip => {}
            b"ansicpg" => ansi = n?,
            b"deff" => group.font = n?,
            b"uc" => group.uc = u8::try_from(n?).ok()?,
            b"u" => {
                let unit = n?;
                if !(-32768..=65535).contains(&unit) {
                    return None;
                }
                text.push(
                    char::from_u32(unit as u16 as u32).unwrap_or(char::REPLACEMENT_CHARACTER),
                );
                fallback = group.uc;
            }
            b"par" | b"line" => text.push('\n'),
            b"tab" => text.push('\t'),
            _ => {}
        }
    }
    None // Missing root terminator.
}

// Bound the aggregate expanded XML even when the ZIP declares false lengths.
// Read only document parts, in memory. Do not unpack arbitrary archive paths.
fn office(bytes: &[u8], ext: &str) -> Outcome {
    office_reader(Cursor::new(bytes), ext, SOURCE_LIMIT)
}

pub(super) fn office_reader(input: impl Read + std::io::Seek, ext: &str, budget: usize) -> Outcome {
    let Ok(mut archive) = zip::ZipArchive::new(input) else {
        return no_text("failed");
    };
    if archive.len() > 4096 {
        return no_text("partial");
    }
    let mut remaining = budget;
    let mut text = String::new();
    let mut main = false;
    for i in 0..archive.len() {
        let Ok(raw) = archive.by_index_raw(i) else {
            return no_text("failed");
        };
        if raw.encrypted() {
            return no_text("encrypted");
        }
        let path = raw.name();
        let wanted = match ext {
            "docx" => path == "word/document.xml",
            "pptx" => path.starts_with("ppt/slides/slide") && path.ends_with(".xml"),
            "xlsx" => {
                path == "xl/sharedStrings.xml"
                    || path.starts_with("xl/worksheets/sheet") && path.ends_with(".xml")
            }
            _ => false,
        };
        if !wanted {
            continue;
        }
        main |= path != "xl/sharedStrings.xml";
        drop(raw);
        let Ok(file) = archive.by_index(i) else {
            return no_text("failed");
        };
        if file.size() > remaining as u64 {
            return (text, "partial");
        }
        // Read selected package parts directly from the decompressor. Check
        // actual decoded length and CRC, including a falsely short ZIP size.
        let expected = file.size();
        let mut part = file.take(expected + 1);
        let Ok(parsed_all) = xml_text(std::io::BufReader::new(&mut part), &mut text) else {
            return no_text("failed");
        };
        // Reaching the text cap leaves unread XML. The ZIP reader only
        // validates the member's CRC at EOF, so drain the bounded remainder.
        if !parsed_all && std::io::copy(&mut part, &mut std::io::sink()).is_err() {
            return no_text("failed");
        }
        if part.limit() != 1 {
            return no_text("failed");
        }
        if !parsed_all {
            return (text, "partial");
        }
        remaining -= expected as usize;
        text.push('\n');
    }
    if ext == "zip" {
        no_text("unsupported")
    } else if !main {
        no_text("failed")
    } else if text.trim().is_empty() {
        no_text("empty_text")
    } else {
        (text, "partial")
    }
}

fn xml_text(bytes: impl std::io::BufRead, text: &mut String) -> Result<bool, ()> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_reader(bytes);
    let mut depth = 0;
    let mut root = false;
    let mut capture = false;
    let mut buffer = Vec::new();
    loop {
        if text.len() >= super::indexer::MAX_STREAM_TEXT_BYTES {
            return Ok(false);
        }
        buffer.clear();
        match reader.read_event_into(&mut buffer).map_err(|_| ())? {
            Event::Start(e) => {
                depth += 1;
                root = true;
                capture = matches!(e.local_name().as_ref(), b"t" | b"v" | b"f");
            }
            Event::End(e) => {
                depth -= 1;
                capture = false;
                if matches!(e.local_name().as_ref(), b"p" | b"c" | b"si" | b"f") {
                    text.push('\n');
                }
            }
            Event::Text(t) if capture => text.push_str(&t.unescape().map_err(|_| ())?),
            Event::CData(t) if capture => text.push_str(&t.decode().map_err(|_| ())?),
            Event::Eof => {
                return if root && depth == 0 {
                    Ok(true)
                } else {
                    Err(())
                }
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zipped(path: &str, data: &[u8]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file(
                path,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
        writer.write_all(data).unwrap();
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn unicode_preserves_case_surrogate_pairs_and_byte_order() {
        let expected = "Orbit café 🦊";
        for little in [true, false] {
            let mut bytes = if little {
                vec![0xff, 0xfe]
            } else {
                vec![0xfe, 0xff]
            };
            bytes.extend(expected.encode_utf16().flat_map(|u| {
                if little {
                    u.to_le_bytes()
                } else {
                    u.to_be_bytes()
                }
            }));
            assert_eq!(
                extract(&bytes, "txt", "text"),
                (expected.to_owned(), "extracted")
            );
            bytes.push(0);
            assert_eq!(extract(&bytes, "txt", "text").1, "partial");
        }
        assert_eq!(
            extract(b"\xef\xbb\xbfOrbit", "log", "text"),
            ("Orbit".into(), "extracted")
        );
    }

    #[test]
    fn windows_text_extensions_use_bounded_text_decoding_and_reject_binary_traces() {
        for ext in ["man", "xrm-ms", "admx", "adml"] {
            let xml = "<assembly><assemblyIdentity name=\"A\"/></assembly>";
            assert_eq!(
                extract(xml.as_bytes(), ext, "other"),
                (xml.into(), "extracted")
            );
            assert_eq!(extract(&[0; 64], ext, "other"), no_text("unsupported"));
        }
        let report = "Version=1\r\nEventType=AppCrash";
        let utf16: Vec<_> = "\u{feff}"
            .encode_utf16()
            .chain(report.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(
            extract(&utf16, "wer", "other"),
            (report.into(), "extracted")
        );
        assert_eq!(extract(b"float4 color", "fx", "other").1, "extracted");
        assert_eq!(
            extract(b"xFcE,\x00\x00\x00", "fx", "other"),
            no_text("unsupported")
        );
    }

    #[test]
    fn bomless_utf16_is_searchable_but_inference_is_partial() {
        let value = "Configuration file path: C:\\Work\\café 🦊";
        for little in [true, false] {
            let mut bytes: Vec<_> = value
                .encode_utf16()
                .flat_map(|c| {
                    if little {
                        c.to_le_bytes()
                    } else {
                        c.to_be_bytes()
                    }
                })
                .collect();
            assert_eq!(extract(&bytes, "inf", "other"), (value.into(), "partial"));
            bytes.push(0x20);
            assert_eq!(extract(&bytes, "inf", "other"), (value.into(), "partial"));
            assert_eq!(extract(&bytes, "bin", "other"), no_text("unsupported"));
        }
        assert_eq!(inferred_utf16_le(b"A\0B\0C\0D\0"), None);
        assert_eq!(inferred_utf16_le(b"A\0B\0C\0D\0E\0F\0G\0\0\0"), None);
    }

    #[test]
    fn misleading_extensions_do_not_index_binary_data_as_text() {
        for bytes in [
            b"%PDF-1.7 not a log".as_slice(),
            b"PK\x03\x04not plain text",
            b"SQLite format 3\0example",
            &[0; 128],
            &[0x83; 128],
        ] {
            assert_eq!(extract(bytes, "log", "text"), no_text("unsupported"));
        }
        assert!(!is_plain_text("settings.plist", "plist", "config"));
        assert!(!is_plain_text("readme.exe", "exe", "executable"));
        assert!(!is_plain_text("unknown", "", "other"));
    }

    #[test]
    fn lossy_or_binary_text_never_reports_full_extraction() {
        for bytes in [b"a\xffb", b"a\0b", b"a\x11b"] {
            assert_eq!(extract(bytes, "txt", "text").1, "partial");
        }
        assert_eq!(extract(b" \n", "txt", "text").1, "empty_text");
        assert_eq!(extract(b"hidden", "bin", "other"), no_text("unsupported"));
        assert_eq!(
            extract(&vec![0; SOURCE_LIMIT + 1], "txt", "text"),
            no_text("partial")
        );
    }

    #[test]
    fn office_parts_preserve_words_across_formatting_runs_and_decode_entities() {
        for (ext, name) in [
            ("docx", "word/document.xml"),
            ("xlsx", "xl/worksheets/sheet1.xml"),
            ("pptx", "ppt/slides/slide1.xml"),
        ] {
            let bytes = zipped(
                name,
                b"<root><p><r><t>Sie</t></r><r><t>rra &amp; Fire</t></r></p></root>",
            );
            let (text, status) = extract(&bytes, ext, "document");
            assert_eq!(status, "partial");
            assert_eq!(text.trim(), "Sierra & Fire");
            let suffixes = match ext {
                "docx" => ["doc", "dot"],
                "xlsx" => ["xls", "xlt"],
                _ => ["ppt", "pot"],
            };
            for suffix in suffixes {
                assert_eq!(extract(&bytes, suffix, "other"), (text.clone(), "legacy"));
            }
        }
    }

    #[test]
    fn office_checks_member_crc_after_reaching_text_limit() {
        let prefix = "a".repeat(super::super::indexer::MAX_STREAM_TEXT_BYTES);
        let xml = format!("<root><t>{prefix}</t><t>{}</t></root>", "b".repeat(65536));
        let mut bytes = zipped("word/document.xml", xml.as_bytes());
        assert_eq!(office(&bytes, "docx"), (prefix, "partial"));

        // Change only the CRC in the central directory. The XML prefix
        // remains readable, but the member fails validation at EOF.
        let header = bytes.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
        bytes[header + 16] ^= 1;
        assert_eq!(office(&bytes, "docx"), no_text("failed"));
    }

    #[test]
    fn rtf_accepts_windows_terminators_only_after_the_root_group() {
        for suffix in [b"".as_slice(), b"\0", b"\r\n\0", b"\r\n\0\x1a"] {
            let bytes = [br"{\rtf1\ansi {\b Search} \{text\}\par}".as_slice(), suffix].concat();
            assert_eq!(
                extract(&bytes, "rtf", "document"),
                ("Search {text}\n".into(), "partial")
            );
        }
        for bad in [
            b"{\\rtf1 open\0".as_slice(),
            b"{\\rtf1 text\0}",
            br"{\rtf1 bad\}",
            br"{\rtf1 first}{second}",
            b"{\\rtf1 text}\0payload",
            br"{\rtf1 \'xz}",
            br"{\rtf1 \bin999999999999999999999 }",
            br"{\rtf1 \bin-1 x}",
            br"{\rtf1 \bin3 x}",
        ] {
            assert_eq!(extract(bad, "rtf", "document"), no_text("failed"));
        }
        let too_deep = format!(r"{{\rtf1 {}word{}}}", "{".repeat(256), "}".repeat(256));
        assert_eq!(
            extract(too_deep.as_bytes(), "rtf", "document"),
            no_text("failed")
        );
    }

    #[test]
    fn rtf_skips_metadata_and_binary_groups_without_indexing_them_as_text() {
        let bytes = br"{\rtf1{\fonttbl{\f0 Hidden;}}{\*\generator Hidden;}{\info{\title Hidden}}A{\pict\bin4 }{\\}B{\object{\objdata 0123abcd}}C}";
        assert_eq!(extract(bytes, "rtf", "document"), ("ABC".into(), "partial"));
        assert_eq!(
            extract(br"{\rtf1{\pict ABCDEF}}", "rtf", "document"),
            no_text("empty_text")
        );
    }

    #[test]
    fn rtf_uses_font_encodings_and_skips_unicode_fallback_bytes() {
        let bytes = br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0\fcharset0 Roman;}{\f1\fcharset128 Gothic;}}Caf\'e9 {\f1\'82\'a0} \u8364\'80{\uc0\u937} \u945?}";
        assert_eq!(
            extract(bytes, "rtf", "document"),
            ("Café あ €Ω α".into(), "partial")
        );
    }

    #[test]
    fn broken_documents_and_non_documents_are_distinguished() {
        for ext in ["pdf", "rtf", "docx", "xlsx", "pptx"] {
            assert_eq!(extract(b"broken", ext, "document"), no_text("failed"));
        }
        let bytes = zipped("word/document.xml", b"<root><t>incomplete");
        assert_eq!(extract(&bytes, "docx", "document"), no_text("failed"));
        assert_eq!(extract(&bytes, "zip", "archive"), no_text("unsupported"));
        let oversized = zipped("word/document.xml", &vec![b' '; SOURCE_LIMIT + 1]);
        assert_eq!(extract(&oversized, "docx", "document"), no_text("partial"));
    }

    #[test]
    fn mail_transfer_encoding_and_multiple_messages() {
        let encoded=b"Subject: Audit\r\nContent-Type: text/plain\r\nContent-Transfer-Encoding: base64\r\n\r\nU2llcnJh\r\n";
        let (body, status) = extract(encoded, "eml", "email");
        assert!(body.contains("Sierra"));
        assert_eq!(status, "partial");
        let mbox=b"From a@example.test 12:01\nSubject: Part1\n\nAlpha\nFrom b@example.test 12:02\nSubject: Part2\n\nBravo\n";
        let (body, status) = extract(mbox, "mbox", "email");
        assert!(body.contains("Alpha") && body.contains("Bravo"));
        assert_eq!(status, "partial");
    }
}
