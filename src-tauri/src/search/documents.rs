//! Range-based document extraction. Keep archives as byte sources and only
//! inflate selected Office parts. Never materialize a whole large package.
use super::{extract, indexer::MAX_CONTENT_SOURCE_BYTES, legacy, range_reader::Reader};
use crate::common::EvidenceByteSource;
use std::{
    io::{Read, Seek, SeekFrom},
    sync::Arc,
};

type Outcome = (String, &'static str);

pub(super) fn streamable(ext: &str, size: u64) -> bool {
    matches!(ext, "docx" | "pptx" | "xlsx")
        || size > MAX_CONTENT_SOURCE_BYTES && (ext == "pdf" || extract::legacy_format(ext))
}

pub(super) fn extract(
    source: Arc<dyn EvidenceByteSource>,
    size: u64,
    ext: &str,
) -> Result<Outcome, String> {
    if ext == "pdf" {
        #[cfg(all(target_os = "macos", core_macos_ocr))]
        return super::ocr::sample_pdf(source, size);
        #[cfg(not(all(target_os = "macos", core_macos_ocr)))]
        return Ok((String::new(), "oversized"));
    }
    let Some(reader) = Reader::new(source, size, ext) else {
        return Ok((String::new(), "oversized"));
    };
    let state = reader.state.clone();
    let output = office(reader, ext);
    if let Some(error) = state.error.take() {
        return Err(error);
    }
    if state.limited.get() {
        return Ok((String::new(), "oversized"));
    }
    Ok(output)
}

fn office(mut reader: Reader, ext: &str) -> Outcome {
    let mut header = [0; 8];
    if reader.read_exact(&mut header).is_err() || reader.seek(SeekFrom::Start(0)).is_err() {
        return (String::new(), "failed");
    }
    if header == *b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1" {
        // Cap OLE allocation tables and each selected logical stream
        // independently of the enclosing file.
        if reader.len > 512 * 1024 * 1024 {
            return (String::new(), "oversized");
        }
        return match legacy::parse_reader(reader, ext) {
            Ok(text) if !text.trim().is_empty() => (text, "legacy"),
            Ok(_) => (String::new(), "empty_text"),
            Err(reason) => (String::new(), reason),
        };
    }
    let format = match ext {
        "doc" | "dot" => "docx",
        "xls" | "xlt" => "xlsx",
        "ppt" | "pps" | "pot" => "pptx",
        _ => ext,
    };
    if !header.starts_with(b"PK\x03\x04") {
        return (
            String::new(),
            if format == ext {
                "failed"
            } else {
                "unsupported"
            },
        );
    }
    // Reject huge or ZIP64 directories before zip builds its name index.
    let tail = reader.len.min(65_535 + 22);
    let Some(end) = reader.range(reader.len - tail, tail as usize) else {
        return (String::new(), "failed");
    };
    let Some(entry) = end
        .windows(22)
        .rev()
        .find(|row| row.starts_with(b"PK\x05\x06"))
    else {
        return (String::new(), "failed");
    };
    let items = u16::from_le_bytes([entry[10], entry[11]]);
    let directory = u32::from_le_bytes(entry[12..16].try_into().unwrap());
    if items > 4096 || directory > 8 * 1024 * 1024 {
        return (String::new(), "oversized");
    }
    if reader.seek(SeekFrom::Start(0)).is_err() {
        return (String::new(), "failed");
    }
    let (text, status) = extract::office_reader(reader, format, 32 * 1024 * 1024);
    if format != ext && !text.is_empty() {
        (text, "legacy")
    } else {
        (text, status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{EvidenceSourceRef, EvidenceSourceResult};
    use std::{
        io::{Cursor, Write},
        sync::atomic::{AtomicUsize, Ordering},
    };
    struct Source(Vec<u8>, AtomicUsize);
    impl EvidenceByteSource for Source {
        fn source_ref(&self) -> EvidenceSourceRef {
            EvidenceSourceRef::LocalFile {
                path: "test.docx".into(),
            }
        }
        fn len(&self) -> EvidenceSourceResult<u64> {
            Ok(self.0.len() as u64)
        }
        fn read_range(&self, offset: u64, size: usize) -> EvidenceSourceResult<Vec<u8>> {
            assert!(size <= 65536);
            self.1.fetch_add(size, Ordering::Relaxed);
            Ok(self.0[offset as usize..offset as usize + size].to_vec())
        }
    }

    #[test]
    fn finds_text_after_large_embedded_object_without_reading_it() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file("word/media/file.bin", opts).unwrap();
        for _ in 0..192 {
            zip.write_all(&[0; 65536]).unwrap();
        }
        zip.start_file("word/document.xml", opts).unwrap();
        zip.write_all(b"<root><p><t>Late document text</t></p></root>")
            .unwrap();
        let source = Arc::new(Source(
            zip.finish().unwrap().into_inner(),
            AtomicUsize::new(0),
        ));
        let result = extract(source.clone(), source.len().unwrap(), "docx").unwrap();
        assert_eq!(result.0.trim(), "Late document text");
        assert_eq!(result.1, "partial");
        assert!(source.1.load(Ordering::Relaxed) < 512 * 1024);
    }
}
