//! Read back CORE's own LVF layout. The acquisition chunk boundaries are
//! per file, so physical E01 sector rounding would lose logical file tails.
use super::types::*;
use flate2::read::ZlibDecoder;
use md5::Digest;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};

fn invalid(reason: &str) -> L01WriteError {
    L01WriteError::Internal(format!("L01 readback failed: {reason}"))
}

fn section(file: &mut BufReader<File>, kind: &[u8; 16]) -> Result<u64, L01WriteError> {
    let start = file.stream_position()?;
    let mut header = [0; SECTION_HEADER_SIZE];
    file.read_exact(&mut header)?;
    let next = u64::from_le_bytes(header[16..24].try_into().unwrap());
    let size = u64::from_le_bytes(header[24..32].try_into().unwrap());
    let terminal = kind == SECTION_TYPE_NEXT || kind == SECTION_TYPE_DONE;
    if &header[..16] != kind
        || header[72..] != adler32(&header[..72]).to_le_bytes()
        || (terminal && (next != 0 || size != SECTION_HEADER_SIZE as u64))
        || (!terminal && start.checked_add(size) != Some(next))
    {
        return Err(invalid("unexpected section, offset or checksum"));
    }
    size.checked_sub(SECTION_HEADER_SIZE as u64)
        .ok_or_else(|| invalid("invalid section length"))
}

fn expect(file: &mut BufReader<File>, expected: &[u8]) -> Result<(), L01WriteError> {
    let mut buf = [0; 8192];
    for part in expected.chunks(buf.len()) {
        file.read_exact(&mut buf[..part.len()])?;
        if &buf[..part.len()] != part {
            return Err(invalid("metadata differs from writer"));
        }
    }
    Ok(())
}

pub(super) fn verify(
    result: &L01WriteResult,
    chunks: &[ChunkDescriptor],
    chunk_size: usize,
    tree: &[u8],
    cancel: Option<&AtomicBool>,
    mut progress: impl FnMut(u64),
) -> Result<(), L01WriteError> {
    let mut md5 = md5::Md5::new();
    let mut sha1 = sha1::Sha1::new();
    let mut bytes = 0u64;
    let mut remaining = chunks.iter();
    let mut encoded = Vec::new();
    let mut decoded = Vec::new();
    for (i, path) in result.output_paths.iter().enumerate() {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err(L01WriteError::Cancelled);
        }
        let mut file = BufReader::new(File::open(path)?);
        let mut header = Vec::new();
        super::sections::write_file_header(&mut header, (i + 1) as u16)?;
        expect(&mut file, &header)?;
        if i == 0 {
            for kind in [
                SECTION_TYPE_HEADER,
                SECTION_TYPE_HEADER2,
                SECTION_TYPE_VOLUME,
            ] {
                let len = section(&mut file, kind)?;
                file.seek(SeekFrom::Current(
                    i64::try_from(len).map_err(|_| invalid("section too long"))?,
                ))?;
            }
        }
        let length = section(&mut file, SECTION_TYPE_SECTORS)?;
        let mut table = ChunkTable::new(file.stream_position()?);
        let mut pos = 0;
        while pos < length {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err(L01WriteError::Cancelled);
            }
            let chunk = remaining
                .next()
                .ok_or_else(|| invalid("extra chunk data"))?;
            table.add_chunk(pos, chunk.compressed_size, chunk.is_compressed);
            pos += u64::from(chunk.compressed_size);
            if pos > length {
                return Err(invalid("chunk crosses sector section"));
            }
            encoded.resize(chunk.compressed_size as usize, 0);
            file.read_exact(&mut encoded)?;
            let data = if chunk.is_compressed {
                decoded.clear();
                let mut decoder = ZlibDecoder::new(encoded.as_slice());
                decoder
                    .by_ref()
                    .take(chunk_size as u64 + 1)
                    .read_to_end(&mut decoded)?;
                if decoded.len() > chunk_size || decoder.total_in() != encoded.len() as u64 {
                    return Err(invalid("invalid compressed chunk"));
                }
                &decoded
            } else {
                &encoded
            };
            bytes += data.len() as u64;
            if bytes > result.total_data_bytes {
                return Err(invalid("excess decoded data"));
            }
            md5.update(data);
            sha1.update(data);
            if remaining.len().is_multiple_of(128) {
                progress(bytes);
            }
        }
        // Require both on-disk tables to point at the exact chunks just decoded.
        let mut serialized = Vec::new();
        super::writer::write_table_data(&mut serialized, &table)?;
        for kind in [SECTION_TYPE_TABLE, SECTION_TYPE_TABLE2] {
            if section(&mut file, kind)? != serialized.len() as u64 {
                return Err(invalid("table length mismatch"));
            }
            expect(&mut file, &serialized)?;
        }
        if i + 1 == result.output_paths.len() {
            if section(&mut file, SECTION_TYPE_LTYPES)? != 4 {
                return Err(invalid("invalid ltypes"));
            }
            expect(&mut file, &[0; 4])?;
            if section(&mut file, SECTION_TYPE_LTREE)? != 48 + tree.len() as u64 {
                return Err(invalid("tree size mismatch"));
            }
            let mut hdr = [0; 48];
            file.read_exact(&mut hdr)?;
            if hdr[24..28] != adler32(&hdr[..24]).to_le_bytes() {
                return Err(invalid("tree header checksum"));
            }
            expect(&mut file, tree)?;
            if section(&mut file, SECTION_TYPE_DATA)?
                != super::writer::DATA_SECTION_DATA_SIZE as u64
            {
                return Err(invalid("data size mismatch"));
            }
            file.seek(SeekFrom::Current(
                super::writer::DATA_SECTION_DATA_SIZE as i64,
            ))?;
            for (kind, digest) in [
                (SECTION_TYPE_HASH, result.md5_hash.as_deref()),
                (SECTION_TYPE_DIGEST, result.sha1_hash.as_deref()),
            ] {
                let value = hex::decode(digest.ok_or_else(|| invalid("missing digest"))?)
                    .map_err(|_| invalid("invalid digest"))?;
                if section(&mut file, kind)? != value.len() as u64 + 4 {
                    return Err(invalid("digest size mismatch"));
                }
                expect(&mut file, &value)?;
                expect(&mut file, &adler32(&value).to_le_bytes())?;
            }
            section(&mut file, SECTION_TYPE_DONE)?;
        } else {
            section(&mut file, SECTION_TYPE_NEXT)?;
        }
        if file.stream_position()? != file.get_ref().metadata()?.len() {
            return Err(invalid("trailing data"));
        }
    }
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(L01WriteError::Cancelled);
    }
    if remaining.len() != 0
        || bytes != result.total_data_bytes
        || Some(hex::encode(md5.finalize())) != result.md5_hash
        || Some(hex::encode(sha1.finalize())) != result.sha1_hash
    {
        return Err(invalid("decoded bytes or MD5/SHA-1 differ from source"));
    }
    Ok(())
}
