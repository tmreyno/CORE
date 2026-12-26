//! Read the MFT as a stream, independent of directory lookups. Inactive names
//! must never be followed through the live filesystem to obtain file contents.
use super::{Disk, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Error;

pub(super) fn u16le(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(b[i..i + 2].try_into().unwrap())
}
pub(super) fn u32le(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
pub(super) fn u64le(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}
pub(super) fn reference(v: u64) -> (u64, u16) {
    (v & 0x0000_ffff_ffff_ffff, (v >> 48) as u16)
}
pub(super) fn text(b: &[u8]) -> Result<String> {
    if !b.len().is_multiple_of(2) {
        return Err("Odd UTF-16 length".into());
    }
    Ok(String::from_utf16(
        &b.as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect::<Vec<_>>(),
    )?)
}

#[derive(Clone, Copy, Serialize)]
pub(super) struct Geometry {
    pub cluster: u64,
    pub clusters: u64,
    pub record_size: u64,
    pub mft_start: u64,
    pub index_size: u64,
}
impl Geometry {
    pub fn parse(disk: &mut Disk) -> Result<Self> {
        let b = disk.read(0, 512)?;
        if &b[3..11] != b"NTFS    " || b[510..] != [85, 170] {
            return Err("Invalid NTFS boot sector".into());
        }
        let sector = u64::from(u16le(&b, 11));
        let per = u64::from(b[13]);
        if !(512..=4096).contains(&sector)
            || !sector.is_power_of_two()
            || !per.is_power_of_two()
            || per > 128
        {
            return Err("Invalid NTFS sector or cluster geometry".into());
        }
        let cluster = sector * per;
        let sectors = u64le(&b, 40);
        if sectors == 0 || sectors > disk.length / sector {
            return Err("Truncated NTFS volume".into());
        }
        let clusters = sectors / per;
        let size = |v: i8| -> Result<u64> {
            let n = if v < 0 {
                1u64.checked_shl(u32::from(v.unsigned_abs())).unwrap_or(0)
            } else {
                v as u64 * cluster
            };
            if !(512..=65536).contains(&n) || !n.is_power_of_two() {
                return Err("Invalid NTFS structure size".into());
            }
            Ok(n)
        };
        let first = u64le(&b, 48);
        if first == 0 || first >= clusters {
            return Err("Invalid MFT origin".into());
        }
        Ok(Self {
            cluster,
            clusters,
            record_size: size(b[64] as i8)?,
            index_size: size(b[68] as i8)?,
            mft_start: first * cluster,
        })
    }
}
#[derive(Clone, Serialize)]
pub(super) struct Run {
    pub lcn: Option<u64>,
    pub count: u64,
}
#[derive(Default)]
pub(super) struct Stream {
    pub id: u16,
    pub name: String,
    pub size: u64,
    pub initialized: u64,
    pub flags: u16,
    pub resident: Option<Vec<u8>>,
    pub runs: Vec<Run>,
    pub low: u64,
}
impl Stream {
    pub fn plain(&self) -> bool {
        self.flags & !0x8000 == 0 && self.low == 0
    }
    pub fn read(&self, disk: &mut Disk, g: Geometry, offset: u64, n: usize) -> Result<Vec<u8>> {
        if !self.plain()
            || offset
                .checked_add(n as u64)
                .is_none_or(|end| end > self.initialized || end > self.size)
        {
            return Err("Invalid NTFS metadata stream read".into());
        }
        if let Some(b) = &self.resident {
            return Ok(b[offset as usize..offset as usize + n].to_vec());
        }
        let mut out = Vec::with_capacity(n);
        let mut at = offset;
        for r in &self.runs {
            let len = r.count * g.cluster;
            if at >= len {
                at -= len;
                continue;
            }
            let pos = r.lcn.ok_or("Sparse metadata stream")? * g.cluster + at;
            let count = (len - at).min((n - out.len()) as u64) as usize;
            out.extend_from_slice(&disk.read(pos, count)?);
            if out.len() == n {
                break;
            }
            at = 0;
        }
        if out.len() != n {
            return Err("Unmapped metadata range".into());
        }
        Ok(out)
    }
}

#[derive(Clone, Serialize)]
pub(super) struct Name {
    pub parent: u64,
    pub parent_seq: u16,
    pub namespace: u8,
    pub name: String,
}
pub(super) fn filename(b: &[u8]) -> Result<Name> {
    if b.len() < 66 || b[64] == 0 || b[65] > 3 || b.len() != 66 + 2 * b[64] as usize {
        return Err("Invalid FILE_NAME bounds".into());
    }
    let (parent, parent_seq) = reference(u64le(b, 0));
    Ok(Name {
        parent,
        parent_seq,
        namespace: b[65],
        name: text(&b[66..])?,
    })
}

#[derive(Default)]
pub(super) struct Record {
    pub sequence: u16,
    pub flags: u16,
    pub links: u16,
    pub base: (u64, u16),
    pub attr_list: bool,
    pub names: Vec<Name>,
    pub data: Vec<Stream>,
    pub bitmap: Option<Stream>,
    pub index: Option<Stream>,
}
impl Record {
    pub fn live(&self) -> bool {
        self.flags & 1 != 0
    }
    pub fn directory(&self) -> bool {
        self.flags & 2 != 0
    }
}
pub(super) fn fixup(bytes: &mut [u8], magic: &[u8; 4]) -> Result<()> {
    if bytes.len() < 512 || !bytes.len().is_multiple_of(512) || bytes[..4] != *magic {
        return Err("Bad NTFS signature or size".into());
    }
    let start = u16le(bytes, 4) as usize;
    let n = u16le(bytes, 6) as usize;
    if n != 1 + bytes.len() / 512 || start < 8 || start + 2 * n > 510 {
        return Err("Invalid USA geometry".into());
    }
    for i in 1..n {
        let end = i * 512;
        if bytes[end - 2..end] != bytes[start..start + 2] {
            return Err("Torn NTFS multi-sector record".into());
        }
        bytes.copy_within(start + i * 2..start + i * 2 + 2, end - 2);
    }
    Ok(())
}

fn parse_runs(mut b: &[u8], g: Geometry) -> Result<Vec<Run>> {
    let mut runs = Vec::new();
    let mut last = 0i128;
    loop {
        let tag = *b.first().ok_or("Unterminated mapping pairs")?;
        if tag == 0 {
            break;
        }
        let n = (tag & 15) as usize;
        let m = (tag >> 4) as usize;
        if n == 0 || n > 8 || m > 8 || b.len() < 1 + n + m {
            return Err("Invalid NTFS mapping pair width".into());
        }
        let mut value = [0u8; 8];
        value[..n].copy_from_slice(&b[1..1 + n]);
        let count = u64::from_le_bytes(value);
        if count == 0 || count > g.clusters {
            return Err("Invalid cluster count".into());
        }
        let lcn = if m == 0 {
            None
        } else {
            let mut delta = [if b[n + m] & 128 != 0 { 255 } else { 0 }; 8];
            delta[..m].copy_from_slice(&b[1 + n..1 + n + m]);
            last += i128::from(i64::from_le_bytes(delta));
            if last < 0 || last + i128::from(count) > i128::from(g.clusters) {
                return Err("Run outside NTFS volume".into());
            }
            Some(last as u64)
        };
        runs.push(Run { lcn, count });
        b = &b[1 + n + m..];
    }
    // A cluster may not describe two logical positions in a single stream.
    // Enforce this before using bootstrap metadata such as the volume bitmap.
    if runs.len() > 1 {
        let mut physical: Vec<_> = runs
            .iter()
            .filter_map(|r| r.lcn.map(|l| (l, l + r.count)))
            .collect();
        physical.sort_unstable();
        if physical.windows(2).any(|w| w[0].1 > w[1].0) {
            return Err("Overlapping data runs".into());
        }
    }
    Ok(runs)
}

fn attr(b: &[u8], g: Geometry, copy: bool) -> Result<Stream> {
    let id = u16le(b, 14);
    let flags = u16le(b, 12);
    let name_len = usize::from(b[9]) * 2;
    let off = u16le(b, 10) as usize;
    let min = if b[8] == 0 { 24 } else { 64 };
    let name = if name_len == 0 {
        String::new()
    } else {
        if off < min || off + name_len > b.len() {
            return Err("Invalid stream name".into());
        }
        text(&b[off..off + name_len])?
    };
    let data_min = if name_len == 0 { min } else { off + name_len };
    if b[8] == 0 {
        let at = u16le(b, 20) as usize;
        let len = u32le(b, 16) as usize;
        if at < data_min || at + len > b.len() {
            return Err("Invalid resident value".into());
        }
        let payload = if copy || !name.is_empty() {
            b[at..at + len].to_vec()
        } else {
            vec![]
        };
        return Ok(Stream {
            id,
            flags,
            name,
            size: len as u64,
            initialized: len as u64,
            resident: Some(payload),
            ..Default::default()
        });
    }
    if b[8] != 1 || b.len() < 64 {
        return Err("Invalid nonresident header".into());
    }
    let at = u16le(b, 32) as usize;
    if at < data_min || at >= b.len() {
        return Err("Invalid runlist offset".into());
    }
    let low = u64le(b, 16);
    let high = u64le(b, 24);
    let runs = parse_runs(&b[at..], g)?;
    let count = runs
        .iter()
        .try_fold(0u64, |a, r| a.checked_add(r.count))
        .ok_or("Run length overflow")?;
    let size = u64le(b, 48);
    let initialized = u64le(b, 56);
    if count > g.clusters
        || (count == 0 && size != 0)
        || (count != 0 && low.checked_add(count - 1) != Some(high))
        || initialized > size
        || size > g.cluster * g.clusters
    {
        return Err("Inconsistent NTFS extent or initialized length".into());
    }
    Ok(Stream {
        id,
        name,
        flags,
        size,
        initialized,
        resident: None,
        runs,
        low,
    })
}

pub(super) fn record(
    b: &mut [u8],
    id: u64,
    g: Geometry,
    allocated: bool,
    volume: &[u8],
) -> Result<Record> {
    fixup(b, b"FILE")?;
    let mut out = Record {
        sequence: u16le(b, 16),
        links: u16le(b, 18),
        flags: u16le(b, 22),
        base: reference(u64le(b, 32)),
        ..Default::default()
    };
    if allocated != out.live() {
        return Err("MFT bitmap and record flags disagree".into());
    }
    let mut instances = Vec::new();
    let mut at = u16le(b, 20) as usize;
    let used = u32le(b, 24) as usize;
    if u16le(b, 4) < 42
        || !u16le(b, 4).is_multiple_of(2)
        || !at.is_multiple_of(8)
        || at < 48
        || at > used
        || used > b.len()
        || u32le(b, 28) as usize != b.len()
        || at < usize::from(u16le(b, 4)) + usize::from(u16le(b, 6)) * 2
    {
        return Err("Invalid MFT record bounds".into());
    }
    let wrong_id = u16le(b, 4) >= 48 && u64::from(u32le(b, 44)) != id;
    while at + 4 <= used {
        let kind = u32le(b, at);
        if kind == u32::MAX {
            if !out.attr_list && out.base == (0, 0) {
                for (i, s) in out.data.iter().enumerate() {
                    if out.data[..i].iter().any(|other| other.name == s.name) {
                        return Err("Ambiguous DATA stream".into());
                    }
                    if s.resident.is_none()
                        && s.low == 0
                        && s.runs.iter().map(|r| r.count).sum::<u64>() * g.cluster < s.size
                    {
                        return Err("Incomplete DATA mapping".into());
                    }
                }
            }
            // Some formatted but unused slots have only STANDARD_INFORMATION and no record number.
            if wrong_id
                && (allocated
                    || u32le(b, 44) != 0
                    || !out.names.is_empty()
                    || !out.data.is_empty()
                    || out.flags != 0
                    || out.links != 0)
            {
                return Err("MFT self-reference mismatch".into());
            }
            return Ok(out);
        }
        if at + 8 > used {
            break;
        }
        let len = u32le(b, at + 4) as usize;
        if len < 24 || !len.is_multiple_of(8) || at + len > used {
            return Err("Invalid NTFS attribute bounds".into());
        }
        let raw = &b[at..at + len];
        at += len;
        let copy = kind != 128 || !allocated || id == 0 || id == 6;
        let s = attr(raw, g, copy)?;
        if instances.contains(&s.id) {
            return Err("Duplicate attribute instance".into());
        }
        instances.push(s.id);
        if kind == 128
            && !allocated
            && s.resident.is_none()
            && s.runs.iter().any(|r| r.lcn.is_none())
            && s.flags & 0x80ff == 0
        {
            return Err("Undeclared sparse data run".into());
        }
        if allocated && !volume.is_empty() {
            for run in &s.runs {
                if let Some(lcn) = run.lcn {
                    if (lcn..lcn + run.count).any(|x| !bit(volume, x)) {
                        return Err("Live allocation marked free in volume bitmap".into());
                    }
                }
            }
        }
        match kind {
            32 => out.attr_list = true,
            48 => out.names.push(filename(
                s.resident.as_deref().ok_or("Nonresident FILE_NAME")?,
            )?),
            128 if !allocated
                || s.resident.is_none()
                || !s.name.is_empty()
                || id == 0
                || id == 6 =>
            {
                out.data.push(s)
            }
            160 if s.name == "$I30" => {
                if out.index.replace(s).is_some() {
                    return Err("Ambiguous index allocation".into());
                }
            }
            176 if (id == 0 && s.name.is_empty()) || (id != 0 && s.name == "$I30") => {
                if out.bitmap.replace(s).is_some() {
                    return Err("Ambiguous allocation map".into());
                }
            }
            _ => {}
        }
    }
    Err(Error::other("No NTFS attribute end marker").into())
}

pub(super) fn bit(map: &[u8], i: u64) -> bool {
    map[(i / 8) as usize] & (1 << (i % 8)) != 0
}
pub(super) struct Table {
    pub geometry: Geometry,
    pub nodes: Vec<Option<Record>>,
    pub volume: Vec<u8>,
    pub slots: Vec<u8>,
    pub mft_runs: Vec<Run>,
    pub mft_sha256: String,
    pub inactive_hashes: std::collections::HashMap<u64, (String, String)>,
}
fn bitmap(s: &Stream, disk: &mut Disk, g: Geometry, count: u64) -> Result<Vec<u8>> {
    let needed = count.div_ceil(8);
    if needed > 512 << 20 || s.size < needed || s.initialized < needed {
        return Err("Truncated or excessive allocation map".into());
    }
    if s.size > needed + 4096 {
        return Err("Excessive bitmap padding".into());
    }
    s.read(disk, g, 0, s.size as usize)
}

impl Table {
    pub fn load(disk: &mut Disk) -> Result<Self> {
        let g = Geometry::parse(disk)?;
        let zero = record(
            &mut disk.read(g.mft_start, g.record_size as usize)?,
            0,
            g,
            true,
            &[],
        )?;
        let mft = zero
            .data
            .iter()
            .find(|s| s.name.is_empty())
            .ok_or("Missing MFT data")?;
        if mft.runs.first().and_then(|r| r.lcn) != Some(g.mft_start / g.cluster)
            || mft.size % g.record_size != 0
            || mft.size < 16 * g.record_size
            || mft.size > 16 << 30
            || mft.size / g.record_size > 8_000_000
        {
            return Err("Invalid or excessive MFT size or origin".into());
        }
        let count = mft.size / g.record_size;
        let slots = bitmap(
            zero.bitmap.as_ref().ok_or("Missing MFT bitmap")?,
            disk,
            g,
            count,
        )?;
        let rec6 = record(
            &mut mft.read(disk, g, 6 * g.record_size, g.record_size as usize)?,
            6,
            g,
            true,
            &[],
        )?;
        let volume = bitmap(
            rec6.data
                .iter()
                .find(|s| s.name.is_empty())
                .ok_or("Missing $Bitmap")?,
            disk,
            g,
            g.clusters,
        )?;
        let mut nodes = Vec::with_capacity(count as usize);
        let mut mft_hash = Sha256::new();
        let mut inactive_hashes = std::collections::HashMap::new();
        let mut cursor = 0;
        while cursor < mft.size {
            let n = (mft.size - cursor).min(4 << 20) as usize;
            let mut bytes = mft.read(disk, g, cursor, n)?;
            mft_hash.update(&bytes);
            for raw in bytes.chunks_exact_mut(g.record_size as usize) {
                let id = nodes.len() as u64;
                let active = bit(&slots, id);
                let entry = if !active && raw.iter().all(|x| *x == 0) {
                    None
                } else {
                    let hash = (!active).then(|| super::sha(raw));
                    let node = record(raw, id, g, active, &volume)
                        .map_err(|e| format!("MFT {id}: {e}"))?;
                    if let Some(h) = hash {
                        inactive_hashes.insert(id, (h, super::sha(raw)));
                    }
                    Some(node)
                };
                nodes.push(entry);
            }
            cursor += n as u64;
        }
        Ok(Self {
            geometry: g,
            nodes,
            volume,
            slots,
            mft_runs: mft.runs.clone(),
            mft_sha256: hex::encode(mft_hash.finalize()),
            inactive_hashes,
        })
    }
    pub fn node(&self, id: u64) -> Option<&Record> {
        self.nodes.get(usize::try_from(id).ok()?)?.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_pairs_reject_aliases_even_for_bootstrap_metadata() -> Result<()> {
        let g = Geometry {
            cluster: 512,
            clusters: 16,
            record_size: 1024,
            mft_start: 512,
            index_size: 4096,
        };
        // Physical span 6..9 followed by 4..7 overlaps despite a negative delta.
        assert!(parse_runs(&[0x11, 3, 6, 0x11, 3, 0xfe, 0], g).is_err());
        assert!(parse_runs(&[0x11, 3, 6, 0x11, 3, 0, 0], g).is_err());
        // Adjacent spans in reverse order and sparse logical gaps remain legal.
        let runs = parse_runs(&[0x11, 3, 6, 0x01, 3, 0x11, 2, 0xfe, 0], g)?;
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].lcn, Some(6));
        assert_eq!(runs[1].lcn, None);
        assert_eq!(runs[2].lcn, Some(4));
        Ok(())
    }
}
