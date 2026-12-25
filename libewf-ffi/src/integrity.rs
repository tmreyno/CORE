//! Additional EWF1 checks for verification. A recovery reader may silently use
//! table2 or a duplicate digest when the primary record has been damaged.
use crate::{Error, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

fn invalid(message: &str) -> Error {
    Error::Libewf(format!("EWF integrity failure: {message}"))
}

fn checksum(bytes: &[u8], section: &str) -> Result<()> {
    let (data, stored) = bytes.split_at(bytes.len() - 4);
    if adler2::adler32_slice(data).to_le_bytes() != stored {
        return Err(invalid(&format!("{section} checksum mismatch")));
    }
    Ok(())
}

// Some native reads return a buffer without reporting the stored chunk's
// checksum error. Verify uncompressed EWF1 chunks against their own trailers.
fn check_stored_chunks(
    file: &mut File,
    table: &[u8],
    entries: &[u8],
    table_offset: u64,
    poll: &mut impl FnMut() -> Result<()>,
) -> Result<()> {
    let base = u64::from_le_bytes(table[8..16].try_into().unwrap());
    let offsets = entries[..entries.len() - 4]
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes);
    let mut iter = offsets.peekable();
    let mut buf = [0u8; 32768];
    let mut since_poll = 0;
    let absolute = |offset: u32| {
        base.checked_add(u64::from(offset & 0x7fff_ffff))
            .ok_or_else(|| invalid("chunk offset overflow"))
    };
    while let Some(raw) = iter.next() {
        let start = absolute(raw)?;
        let end = match iter.peek() {
            Some(&next) => absolute(next)?,
            None => table_offset,
        };
        if end <= start || end > table_offset {
            return Err(invalid("invalid chunk offsets"));
        }
        if raw & 0x8000_0000 != 0 {
            continue;
        }
        let mut remaining = (end - start)
            .checked_sub(4)
            .ok_or_else(|| invalid("short stored chunk"))?;
        file.seek(SeekFrom::Start(start))?;
        let mut adler = adler2::Adler32::new();
        while remaining != 0 {
            let n = remaining.min(buf.len() as u64) as usize;
            file.read_exact(&mut buf[..n])?;
            adler.write_slice(&buf[..n]);
            remaining -= n as u64;
            since_poll += n;
            if since_poll >= 8 * 1024 * 1024 {
                poll()?;
                since_poll = 0;
            }
        }
        let mut trailer = [0; 4];
        file.read_exact(&mut trailer)?;
        if adler.checksum() != u32::from_le_bytes(trailer) {
            return Err(invalid("stored chunk checksum mismatch"));
        }
    }
    Ok(())
}

/// Check modern EWF1 segment structure against the reader's embedded digests.
/// Callers still need to decode the media and compare its computed digests.
pub fn check_segments(
    paths: &[PathBuf],
    md5: Option<&str>,
    sha1: Option<&str>,
    mut poll: impl FnMut() -> Result<()>,
) -> Result<()> {
    if paths.is_empty() {
        return Err(invalid("empty segment list"));
    }
    for (index, path) in paths.iter().enumerate() {
        let mut file = File::open(path)?;
        let end = file.metadata()?.len();
        let mut signature = [0; 13];
        file.read_exact(&mut signature)?;
        if &signature[..8] != b"EVF\x09\x0d\x0a\xff\0"
            || usize::from(u16::from_le_bytes([signature[9], signature[10]])) != index + 1
        {
            return Err(invalid("unexpected segment signature or sequence"));
        }
        let mut pos = 13u64;
        let mut primary = None;
        let mut sectors_end = None;
        loop {
            file.seek(SeekFrom::Start(pos))?;
            let mut header = [0; 76];
            file.read_exact(&mut header)?;
            checksum(&header, "section header")?;
            let name = header[..16].split(|b| *b == 0).next().unwrap();
            let next = u64::from_le_bytes(header[16..24].try_into().unwrap());
            let len = u64::from_le_bytes(header[24..32].try_into().unwrap());
            if matches!(name, b"next" | b"done") {
                if (name == b"done") != (index + 1 == paths.len())
                    || end - pos != 76
                    || next != pos
                    || !matches!(len, 0 | 76)
                {
                    return Err(invalid(
                        "missing or unexpected segment or invalid terminator",
                    ));
                }
                break;
            }
            if len < 76 || pos.checked_add(len) != Some(next) || next > end {
                return Err(invalid("invalid section bounds"));
            }
            let size = len - 76;
            match name {
                b"error2" => {
                    return Err(invalid(
                        "acquisition error table present, source fidelity cannot be verified",
                    ))
                }
                b"sectors" => sectors_end = Some(next),
                b"table" | b"table2" => {
                    let mut table = [0; 24];
                    file.read_exact(&mut table)?;
                    checksum(&table, "table header")?;
                    let count = u32::from_le_bytes(table[..4].try_into().unwrap());
                    if count > 65536 || size != 28 + 4 * u64::from(count) {
                        return Err(invalid("invalid chunk table length"));
                    }
                    let mut entries = vec![0; size as usize - 24];
                    file.read_exact(&mut entries)?;
                    checksum(&entries, "chunk table")?;
                    if name == b"table" {
                        poll()?;
                        if sectors_end.take() == Some(pos) {
                            check_stored_chunks(&mut file, &table, &entries, pos, &mut poll)?;
                        }
                        primary = Some((table, entries));
                    } else if primary.take() != Some((table, entries)) {
                        return Err(invalid("conflicting chunk tables"));
                    }
                }
                b"hash" | b"digest" => {
                    if size != if name == b"hash" { 36 } else { 80 } {
                        return Err(invalid("invalid digest section length"));
                    }
                    let mut data = vec![0; size as usize];
                    file.read_exact(&mut data)?;
                    checksum(&data, "digest section")?;
                    if data[..16] != [0; 16] && Some(hex::encode(&data[..16])).as_deref() != md5 {
                        return Err(invalid("conflicting embedded MD5"));
                    }
                    if name == b"digest"
                        && data[16..36] != [0; 20]
                        && Some(hex::encode(&data[16..36])).as_deref() != sha1
                    {
                        return Err(invalid("conflicting embedded SHA-1"));
                    }
                }
                _ => {}
            }
            pos = next;
        }
    }
    Ok(())
}
