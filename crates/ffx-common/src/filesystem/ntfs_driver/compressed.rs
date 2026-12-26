//! Read ordinary NTFS compressed streams in bounded 16-cluster units.
//! A unit is all sparse, all raw, or allocated LZNT1 bytes then sparse padding.
use ntfs::{attribute_value::NtfsAttributeValue, Ntfs, NtfsAttribute};
use std::io::{self, Read, Seek, SeekFrom};

const CHUNK: usize = 4096;
const UNIT: usize = 16 * CHUNK;
const MAX_READ: usize = 64 * 1024 * 1024;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Invalid or unsupported compressed NTFS stream",
    )
}

pub(super) fn read<T: Read + Seek>(
    disk: &mut T,
    fs: &Ntfs,
    attr: &NtfsAttribute<'_, '_>,
    offset: u64,
    len: usize,
) -> io::Result<Vec<u8>> {
    // ntfs 0.4 does not expose the compression exponent or initialized size.
    // Restrict the raw header check to contiguous records outside fixup words.
    let at = attr.position().value().ok_or_else(invalid)?.get();
    if attr.is_resident()
        || attr.attribute_length() < 72
        || fs.cluster_size() != CHUNK as u32
        || fs.file_record_size() > fs.cluster_size()
        || at % 512 + 72 > 510
        || attr.flags() != ntfs::NtfsAttributeFlags::COMPRESSED
    {
        return Err(invalid());
    }
    let mut header = [0u8; 72];
    disk.seek(SeekFrom::Start(at))?;
    disk.read_exact(&mut header)?;
    let number = |i: usize| u64::from_le_bytes(header[i..i + 8].try_into().unwrap());
    let size = attr.value_length();
    let allocated = number(40);
    let run_offset = u16::from_le_bytes([header[32], header[33]]) as u32;
    if header[8] != 1
        || header[12..14] != [1, 0]
        || number(16) != 0
        || number(24)
            .checked_add(1)
            .and_then(|n| n.checked_mul(CHUNK as u64))
            != Some(allocated)
        || run_offset < 72
        || run_offset >= attr.attribute_length()
        || header[34..36] != [4, 0]
        || number(48) != size
        || number(56) != size
        || allocated < size
        || allocated % UNIT as u64 != 0
    {
        return Err(invalid());
    }
    let NtfsAttributeValue::NonResident(data) = attr.value(disk).map_err(io::Error::other)? else {
        return Err(invalid());
    };
    let runs = data.data_runs().map(|run| {
        let run = run.map_err(io::Error::other)?;
        let pos = run.data_position().value().map(|v| v.get());
        if pos.is_some_and(|p| {
            p.checked_add(run.allocated_size())
                .is_none_or(|end| end > fs.size())
        }) {
            return Err(invalid());
        }
        Ok((pos, run.allocated_size()))
    });
    read_units(disk, runs, size, allocated, number(64), offset, len)
}

fn read_units<T: Read + Seek>(
    disk: &mut T,
    runs: impl Iterator<Item = io::Result<(Option<u64>, u64)>>,
    size: u64,
    allocated: u64,
    physical: u64,
    offset: u64,
    len: usize,
) -> io::Result<Vec<u8>> {
    let end = offset
        .checked_add(len as u64)
        .filter(|&n| n <= size)
        .ok_or_else(invalid)?;
    if len > MAX_READ {
        return Err(invalid());
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let mut output = Vec::with_capacity(len);
    let mut packed = Vec::with_capacity(UNIT);
    let unit = UNIT as u64;
    let first = offset / unit * unit;
    let last = end.checked_next_multiple_of(unit).ok_or_else(invalid)?;
    let mut cursor = 0u64;
    let mut used = 0u64;
    let mut sparse = false;
    for run in runs {
        let (pos, length) = run?;
        let stop = cursor
            .checked_add(length)
            .filter(|&n| n <= allocated)
            .ok_or_else(invalid)?;
        if length == 0
            || length % CHUNK as u64 != 0
            || (pos.is_some() && sparse && !cursor.is_multiple_of(unit))
        {
            return Err(invalid());
        }
        sparse = pos.is_none();
        if !sparse {
            used += length;
        }
        // Skip whole runs outside the requested units, including large holes.
        let mut p = cursor.max(first);
        while p < stop.min(last) {
            let base = p / unit * unit;
            let next = stop.min(base + unit);
            if let Some(addr) = pos {
                disk.seek(SeekFrom::Start(
                    addr.checked_add(p - cursor).ok_or_else(invalid)?,
                ))?;
                let old = packed.len();
                packed.resize(old + (next - p) as usize, 0);
                disk.read_exact(&mut packed[old..])?;
            }
            if next == base + unit {
                let from = offset.saturating_sub(base) as usize;
                let to = (end - base).min(unit) as usize;
                match packed.len() {
                    0 => output.resize(output.len() + to - from, 0),
                    UNIT => output.extend_from_slice(&packed[from..to]),
                    _ => {
                        let block = decode(&packed, (size - base).min(unit) as usize)?;
                        output.extend_from_slice(&block[from..to]);
                    }
                }
                packed.clear();
            }
            p = next;
        }
        cursor = stop;
    }
    if output.len() != len || cursor != allocated || used != physical {
        return Err(invalid());
    }
    Ok(output)
}

// Each LZNT1 sub-block has its own 4 KiB history. A phrase may overlap
// its source but must never reference another sub-block or overrun this one.
fn decode(mut bytes: &[u8], need: usize) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(UNIT);
    while out.len() < need {
        let h = u16::from_le_bytes(bytes.first_chunk::<2>().copied().ok_or_else(invalid)?);
        let n = (h as usize & 4095) + 1;
        if h & 0x7000 != 0x3000 || bytes.len() < 2 + n {
            return Err(invalid());
        }
        let mut data = &bytes[2..2 + n];
        bytes = &bytes[2 + n..];
        let start = out.len();
        if h & 0x8000 == 0 {
            out.extend_from_slice(data);
        } else {
            while !data.is_empty() {
                let flags = data[0];
                data = &data[1..];
                if data.is_empty() {
                    return Err(invalid());
                }
                for bit in 0..8 {
                    if data.is_empty() {
                        break;
                    }
                    let history = out.len() - start;
                    if history >= CHUNK {
                        return Err(invalid());
                    }
                    if flags & (1 << bit) == 0 {
                        out.push(data[0]);
                        data = &data[1..];
                    } else {
                        let token = u16::from_le_bytes(
                            data.first_chunk::<2>().copied().ok_or_else(invalid)?,
                        ) as usize;
                        data = &data[2..];
                        let mut shift = 12;
                        while history > (1 << (16 - shift)) {
                            shift -= 1;
                        }
                        let distance = (token >> shift) + 1;
                        let count = (token & ((1 << shift) - 1)) + 3;
                        if distance > history || count > CHUNK - history {
                            return Err(invalid());
                        }
                        for _ in 0..count {
                            out.push(out[out.len() - distance]);
                        }
                    }
                }
            }
        }
        if out.len() - start != CHUNK && out.len() < need {
            return Err(invalid());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn reads_raw_sparse_and_compressed_ranges() {
        let mut bytes = vec![b'R'; UNIT + CHUNK];
        // One literal A and a self-overlapping phrase repeating it 4095 times.
        bytes[UNIT..UNIT + 6].copy_from_slice(&[3, 0xb0, 2, b'A', 0xfc, 0x0f]);
        let runs = [
            (Some(0), UNIT as u64),
            (None, UNIT as u64),
            (Some(UNIT as u64), CHUNK as u64),
            (None, (UNIT - CHUNK) as u64),
        ];
        let mut disk = Cursor::new(bytes);
        let mut read = |at, len| {
            read_units(
                &mut disk,
                runs.into_iter().map(Ok),
                (2 * UNIT + CHUNK) as u64,
                (3 * UNIT) as u64,
                (UNIT + CHUNK) as u64,
                at,
                len,
            )
        };
        assert_eq!(read((UNIT - 1) as u64, 3).unwrap(), [b'R', 0, 0]);
        assert_eq!(
            read((UNIT * 2 - 2) as u64, 5).unwrap(),
            [0, 0, b'A', b'A', b'A']
        );
        assert_eq!(read((UNIT * 2 + 4093) as u64, 3).unwrap(), b"AAA");
        assert!(read((UNIT * 2 + 4093) as u64, 4).is_err());
    }

    #[test]
    fn rejects_invalid_lznt1_chunks() {
        for data in [
            &[0, 0][..],
            &[1, 0x30, 1],
            &[2, 0xb0, 1, 0, 0],
            &[1, 0xb0, 1, 0],
            &[3, 0xb0, 2, b'A', 0xfd, 0x0f],
            &[0, 0xb0, 0],
        ] {
            assert!(decode(data, 1).is_err(), "{data:?}");
        }
        assert_eq!(decode(&[2, 0x30, b'a', b'b', b'c'], 3).unwrap(), b"abc");
    }

    #[test]
    fn rejects_missing_misordered_truncated_and_oversized_runs() {
        let c = CHUNK as u64;
        let u = UNIT as u64;
        for runs in [
            vec![(None, c), (Some(0), u - c)],
            vec![(None, c)],
            vec![(Some(0), u)],
            vec![(Some(u64::MAX), u)],
            vec![(None, u + c)],
        ] {
            assert!(read_units(
                &mut Cursor::new([0u8; 1]),
                runs.into_iter().map(Ok),
                u,
                u,
                u,
                0,
                1
            )
            .is_err());
        }
        assert!(read_units(
            &mut Cursor::new([]),
            std::iter::empty(),
            u64::MAX,
            u,
            0,
            0,
            MAX_READ + 1
        )
        .is_err());
    }
}
