//! FTK Imager v4 logical acquisition hashes. See the format references in
//! https://github.com/abrignoni/ewfprobe#readme and pcbje/pyad1 reader.py.
//! Physical segment headers, block addresses and zlib streams are excluded.
//! Check their layout separately so a broken chain cannot verify a prefix.
use crate::{
    parser::Session,
    utils::{read_segment_header, segment_span},
};
use ffx_common::hash::{HashAlgorithm, StreamingHasher};
use ffx_errors::ContainerError as Error;
use std::collections::BTreeSet;

fn invalid(message: &str) -> Error {
    Error::ParseError(format!("AD1 acquisition: {message}"))
}

/// FTK logs record MD5 and SHA-1. Other algorithms remain physical checksums.
pub fn hash_for_verification(
    path: &str,
    algorithm: &str,
    progress: impl FnMut(u64, u64),
) -> Result<String, Error> {
    let algo = algorithm.parse()?;
    if matches!(algo, HashAlgorithm::Md5 | HashAlgorithm::Sha1) {
        acquisition_hash(path, algo, progress)
    } else {
        crate::hash_segments_with_progress(path, algorithm, progress)
    }
}

struct Stream {
    session: Session,
    offset: u64,
    limit: u64,
    cache: Vec<u8>,
    used: usize,
}
impl Stream {
    fn take(&mut self, mut out: &mut [u8]) -> Result<(), Error> {
        if out.len() as u64 > self.limit - self.offset {
            return Err(invalid("record exceeds image bounds"));
        }
        while !out.is_empty() {
            if self.used == self.cache.len() {
                let n = (self.limit - self.offset).min(2 * 1024 * 1024) as usize;
                self.cache = self.session.read_bytes(self.offset, n)?;
                self.used = 0;
            }
            let n = out.len().min(self.cache.len() - self.used);
            out[..n].copy_from_slice(&self.cache[self.used..self.used + n]);
            self.used += n;
            self.offset += n as u64;
            out = &mut out[n..];
        }
        Ok(())
    }
    fn number<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let mut b = [0; N];
        self.take(&mut b)?;
        Ok(b)
    }
    fn u64(&mut self) -> Result<u64, Error> {
        Ok(u64::from_le_bytes(self.number()?))
    }
    fn feed(&mut self, hash: &mut StreamingHasher, mut len: u64) -> Result<(), Error> {
        let mut buf = [0; 8192];
        while len > 0 {
            let n = len.min(buf.len() as u64) as usize;
            self.take(&mut buf[..n])?;
            hash.update(&buf[..n]);
            len -= n as u64;
        }
        Ok(())
    }
}

fn acquisition_hash(
    path: &str,
    algo: HashAlgorithm,
    mut progress: impl FnMut(u64, u64),
) -> Result<String, Error> {
    let mut session = Session::open_lazy(path)?;
    if !session.missing_segments.is_empty() {
        return Err(Error::SegmentError(format!(
            "Missing AD1 segments {:?}",
            session.missing_segments
        )));
    }
    let h = &session.segment_header;
    let span = segment_span(h.fragments_size);
    let mut total = 0u64;
    for (i, file) in session.files.iter_mut().enumerate() {
        let part = read_segment_header(file.as_mut().ok_or_else(|| invalid("missing segment"))?)?;
        let len = session.file_sizes[i];
        if part.segment_index as usize != i + 1
            || part.segment_number != h.segment_number
            || part.fragments_size != h.fragments_size
            || part.header_size != 512
            || len == 0
            || len > span
            || (i + 1 < session.file_sizes.len() && len != span)
        {
            return Err(Error::SegmentError(format!(
                "Damaged or out-of-order AD1 segment {}",
                i + 1
            )));
        }
        total = total
            .checked_add(len)
            .ok_or_else(|| invalid("image size overflow"))?;
    }
    let header = &session.logical_header;
    let first = header.first_item_addr;
    let footer = header.attrguid_footer_addr;
    if header.image_version != 4
        || header.zlib_chunk_size != 65536
        || first < 92
        || first > footer
        || footer >= total
    {
        return Err(invalid(
            "unsupported logical header or invalid footer address",
        ));
    }
    let mut image = StreamingHasher::new(algo);
    let mut contents = StreamingHasher::new(algo);
    // Feed structure in FTK order, followed by the binary digest of file bytes.
    let mut s = Stream {
        session,
        offset: 0,
        limit: first,
        cache: vec![],
        used: 0,
    };
    s.feed(&mut image, first)?;
    s.offset = footer;
    s.limit = total;
    s.feed(&mut image, total - footer)?;
    s.offset = first;
    s.limit = footer;
    // Follow the tree in physical address order without materializing it.
    let mut pending = BTreeSet::from([first]);
    // Highly compressed, multi-GB entries may take many seconds per MiB.
    // Keep progress moving even when the input offset advances slowly.
    let mut last = std::time::Instant::now();
    let mut compressed = Vec::new();
    let mut decoded = vec![0; 65537];
    let mut decoder = flate2::Decompress::new(true);
    while let Some(addr) = pending.pop_first() {
        if addr != s.offset {
            return Err(invalid("unreachable or overlapping item data"));
        }
        let item = s.number::<48>()?;
        image.update(&item);
        let word = |i: usize| u64::from_le_bytes(item[i..i + 8].try_into().unwrap());
        for link in [word(0), word(8)] {
            if link != 0 && (link <= addr || link >= footer || !pending.insert(link)) {
                return Err(invalid("invalid item link"));
            }
        }
        let mut metadata = word(16);
        let table = word(24);
        let mut remaining = word(32);
        let name = u32::from_le_bytes(item[44..48].try_into().unwrap());
        s.feed(&mut image, u64::from(name) + 8)?;
        if table != 0 {
            if table != s.offset {
                return Err(invalid("misplaced chunk table"));
            }
            let count = s.u64()?;
            if count != remaining.div_ceil(65536)
                || count >= (footer - s.offset) / 8
                || count > 16_777_216
            {
                return Err(invalid("invalid chunk count"));
            }
            let mut bounds = Vec::with_capacity(count as usize + 1);
            for _ in 0..=count {
                bounds.push(s.u64()?);
            }
            for pair in bounds.windows(2) {
                if pair[0] != s.offset
                    || pair[1] <= s.offset
                    || pair[1] > footer
                    || pair[1] - s.offset > 1024 * 1024
                {
                    return Err(invalid("invalid compressed block range"));
                }
                compressed.resize((pair[1] - s.offset) as usize, 0);
                s.take(&mut compressed)?;
                decoder.reset(true);
                let status = decoder
                    .decompress(&compressed, &mut decoded, flate2::FlushDecompress::Finish)
                    .map_err(|e| invalid(&format!("damaged block at {} ({e})", pair[0])))?;
                let n = decoder.total_out();
                if status != flate2::Status::StreamEnd
                    || decoder.total_in() != compressed.len() as u64
                    || n != remaining.min(65536)
                {
                    return Err(invalid("incomplete or oversized zlib block"));
                }
                contents.update(&decoded[..n as usize]);
                remaining -= n;
                if last.elapsed().as_millis() >= 150 {
                    progress(s.offset, total);
                    last = std::time::Instant::now();
                }
            }
        }
        if remaining != 0 {
            return Err(invalid("missing file content"));
        }
        while metadata != 0 {
            if metadata != s.offset {
                return Err(invalid("invalid metadata link"));
            }
            let record = s.number::<20>()?;
            image.update(&record);
            metadata = u64::from_le_bytes(record[..8].try_into().unwrap());
            s.feed(
                &mut image,
                u32::from_le_bytes(record[16..].try_into().unwrap()).into(),
            )?;
        }
    }
    if s.offset != footer {
        return Err(invalid("unreferenced data before footer"));
    }
    image.update(&hex::decode(contents.finalize()).map_err(|_| invalid("invalid content digest"))?);
    progress(total, total);
    Ok(image.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{verify_against_log, VerifyStatus};
    use std::fs;

    #[test]
    fn ftk_structure_and_content_are_distinct_from_segment_bytes() {
        // Single item "a", zlib-compressed "abc". Reference values generated
        // independently with hashlib(header + footer + item + digest(b"abc")).
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.ad1");
        let path = file.to_str().unwrap();
        let mut raw = vec![0u8; 512 + 216];
        raw[..15].copy_from_slice(b"ADSEGMENTEDFILE");
        raw[24] = 1;
        raw[28] = 1;
        raw[34] = 1;
        raw[41] = 2;
        let data = &mut raw[512..];
        data[..14].copy_from_slice(b"ADLOGICALIMAGE");
        data[16] = 4;
        data[20] = 1;
        data[26] = 1;
        data[36] = 92;
        data[60] = 184;
        data[92 + 24] = 149;
        data[92 + 32] = 3;
        data[92 + 44] = 1;
        data[140] = b'a';
        data[149] = 1;
        data[157] = 173;
        data[165] = 184;
        data[173..184].copy_from_slice(&[120, 156, 75, 76, 74, 6, 0, 2, 77, 1, 39]);
        data[184..192].copy_from_slice(b"ATTRGUID");
        data[200..208].copy_from_slice(b"LOCSGUID");
        fs::write(&file, &raw).unwrap();
        let md5 = "68b4b2e9b337c4b280c3965052867e0f";
        let sha1 = "b50528b68783c0aba46af29a9895d0e4a1883336";
        fs::write(format!("{path}.txt"),format!("[Computed Hashes]\n MD5 checksum: {md5}\n SHA1 checksum: {sha1}\nImage Verification Results:\n MD5 checksum: {md5} : verified\n")).unwrap();
        for algo in ["MD5", "SHA-1"] {
            let r = verify_against_log(path, algo).unwrap();
            assert_eq!(r.status, VerifyStatus::Ok);
            assert_ne!(
                r.computed.unwrap(),
                crate::hash_segments(path, algo).unwrap()
            );
        }
        assert_eq!(
            hash_for_verification(path, "SHA-256", |_, _| {}).unwrap(),
            crate::hash_segments(path, "SHA-256").unwrap()
        );
        raw[512 + 140] = b'b';
        fs::write(&file, &raw).unwrap();
        assert_eq!(
            verify_against_log(path, "md5").unwrap().status,
            VerifyStatus::Nok
        );
        raw[512 + 176] ^= 1;
        fs::write(&file, &raw).unwrap();
        assert!(verify_against_log(path, "sha1").is_err());
    }
}
