//! Residual $I30 entries are directory-name hints only. A matching live MFT
//! name is common after index rebalancing and is not evidence of deletion.
use super::ntfs::*;
use super::{sha, Disk, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::ops::Range;

// Bound the physical worklist and the distinct-reference accounting on hostile
// metadata. Exceeding either limit aborts rather than silently dropping rows.
const MAX_BUFFERS: usize = 4 << 20;
const MAX_KEYS: usize = 2 << 20;

#[derive(Default, Serialize)]
struct Counts {
    live_directories: u64,
    directories_with_index_allocation: u64,
    extension_records_with_i30: u64,
    buffers: u64,
    bitmap_active: u64,
    bitmap_inactive: u64,
    beyond_size: u64,
    beyond_size_zero: u64,
    uninitialized_index_buffers: u64,
    validated_buffers: u64,
    index_slack_bytes: u64,
    nonzero_slack_ranges: u64,
    hints: u64,
    active_buffer_hints: u64,
    inactive_buffer_hints: u64,
    parent_seq_match: u64,
    parent_seq_mismatch: u64,
    live_child: u64,
    live_seq_match: u64,
    live_seq_mismatch: u64,
    live_fullname_match: u64,
    live_fullname_mismatch: u64,
    inactive_child: u64,
    inactive_seq_match: u64,
    inactive_seq_mismatch: u64,
    other_child: u64,
    unique_parent_dirs: usize,
    unique_child_ids: usize,
    unique_reference_keys: usize,
}

#[derive(Default)]
struct Summary {
    counts: Counts,
    parents: HashSet<u64>,
    children: HashSet<u64>,
    keys: HashSet<(u64, u16, u64, u16, String)>,
}

#[derive(Clone, Copy)]
struct Buffer {
    // Absolute byte offset of the first on-disk sector before USA restoration.
    offset: u64,
    parent: u64,
    parent_seq: u16,
    vcn: u64,
    active: bool,
    beyond_size: bool,
}

#[derive(Default)]
struct Attributes<'a> {
    allocation: Option<&'a Stream>,
    bitmap: Option<&'a Stream>,
}

// An entire attribute can live in an extension FILE record. Resolve that
// record only against a live base with the precise reference and an attribute
// list. Never concatenate fragments or replace another attribute of that kind.
fn attributes<'a>(table: &'a Table, counts: &mut Counts) -> Result<HashMap<u64, Attributes<'a>>> {
    let mut by_directory = HashMap::<u64, Attributes>::new();
    for (id, node) in table.nodes.iter().enumerate() {
        let Some(node) = node.as_ref().filter(|n| n.live()) else {
            continue;
        };
        let parent = if node.base == (0, 0) {
            if !node.directory() {
                continue;
            }
            counts.live_directories += 1;
            id as u64
        } else {
            if node.index.is_none() && node.bitmap.is_none() {
                continue;
            }
            let (base, sequence) = node.base;
            if sequence == 0
                || !table.node(base).is_some_and(|dir| {
                    dir.live()
                        && dir.directory()
                        && dir.base == (0, 0)
                        && dir.sequence == sequence
                        && dir.attr_list
                })
            {
                return Err(format!("Invalid $I30 base reference in MFT {id}").into());
            }
            counts.extension_records_with_i30 += 1;
            base
        };
        if node.index.is_none() && node.bitmap.is_none() {
            continue;
        }
        let attrs = by_directory.entry(parent).or_default();
        for (source, dest) in [
            (&node.index, &mut attrs.allocation),
            (&node.bitmap, &mut attrs.bitmap),
        ] {
            let Some(s) = source else { continue };
            if !s.plain()
                || s.name != "$I30"
                || dest.replace(s).is_some()
                || (s.resident.is_none()
                    && (s.runs.iter().any(|r| r.lcn.is_none())
                        || s.runs.iter().map(|r| r.count).sum::<u64>()
                            < s.size.div_ceil(table.geometry.cluster)))
            {
                return Err(
                    format!("Ambiguous or incomplete $I30 attribute for MFT {parent}").into(),
                );
            }
        }
    }
    Ok(by_directory)
}

// The index bitmap counts index *buffers*, whereas VCNs count clusters for
// the supported geometries. Never report a linear on-disk range across a gap.
fn buffers(table: &Table, disk: &mut Disk, counts: &mut Counts) -> Result<Vec<Buffer>> {
    let g = table.geometry;
    let step = g.index_size / g.cluster;
    let mut work = Vec::new();
    for (id, attrs) in attributes(table, counts)? {
        let dir = table.node(id).ok_or("Missing $I30 base")?;
        let stream = attrs.allocation.ok_or("Missing $I30 index allocation")?;
        counts.directories_with_index_allocation += 1;
        if !stream.plain() || stream.resident.is_some() || !stream.size.is_multiple_of(g.index_size)
        {
            return Err(format!("Invalid $I30 allocation in MFT {id}").into());
        }
        let total = stream.size / g.index_size;
        if total > (MAX_BUFFERS - work.len()) as u64 {
            return Err("Too many INDX buffers".into());
        }
        let map = if total == 0 {
            Vec::new()
        } else {
            let bm = attrs.bitmap.ok_or("Missing $I30 bitmap")?;
            bm.read(disk, g, 0, total.div_ceil(8) as usize)?
        };
        let mut vcn = 0;
        let mut runs = stream.runs.iter().peekable();
        while let Some(run) = runs.next() {
            let start = run.lcn.ok_or("Sparse $I30 allocation")?;
            let mut span = run.count;
            while let Some(next) = runs.next_if(|r| r.lcn == Some(start + span)) {
                span += next.count;
            }
            if !span.is_multiple_of(step) {
                return Err(format!("Fragmented INDX buffer in MFT {id}").into());
            }
            if span / step > (MAX_BUFFERS - work.len()) as u64 {
                return Err("Too many allocated INDX buffers".into());
            }
            for lcn in (start..start + span).step_by(step as usize) {
                let block = vcn / step;
                let beyond_size = block >= total;
                let active = !beyond_size && bit(&map, block);
                if active && (block + 1) * g.index_size > stream.initialized {
                    return Err(format!("Active INDX beyond initialized data in MFT {id}").into());
                }
                work.push(Buffer {
                    offset: disk.base + lcn * g.cluster,
                    parent: id,
                    parent_seq: dir.sequence,
                    vcn,
                    active,
                    beyond_size,
                });
                vcn += step;
            }
        }
        if vcn / step < total {
            return Err(format!("Incomplete $I30 mapping in MFT {id}").into());
        }
    }
    work.sort_unstable_by_key(|b| b.offset);
    if work
        .windows(2)
        .any(|w| w[1].offset - w[0].offset < g.index_size)
    {
        return Err("Overlapping INDX buffers".into());
    }
    Ok(work)
}

// Validate the used entry chain through its terminal marker before trusting
// the declared start of slack. Header offsets are relative to INDEX_HEADER.
fn restore(block: &mut [u8], vcn: u64) -> Result<Range<usize>> {
    fixup(block, b"INDX")?;
    let usa = usize::from(u16le(block, 4));
    let count = usize::from(u16le(block, 6));
    let start = 24 + u32le(block, 24) as usize;
    let end = 24 + u32le(block, 28) as usize;
    let limit = 24 + u32le(block, 32) as usize;
    if u64le(block, 16) != vcn
        || usa < 40
        || !usa.is_multiple_of(2)
        || usa + 2 * count > start
        || start >= end
        || end > limit
        || limit != block.len()
        || !(start | end).is_multiple_of(8)
    {
        return Err("Invalid INDX header, VCN or entry boundaries".into());
    }
    let mut p = start;
    while p + 16 <= end {
        let n = usize::from(u16le(block, p + 8));
        let key = usize::from(u16le(block, p + 10));
        let flags = u16le(block, p + 12);
        let minimum = 16 + key + 8 * usize::from(flags & 1);
        if flags > 3 || n < minimum || !n.is_multiple_of(8) || p + n > end {
            return Err("Invalid INDX entry chain".into());
        }
        p += n;
        if flags & 2 != 0 {
            if p == end && key == 0 {
                return Ok(start..end);
            }
            break;
        }
    }
    Err("Missing or misplaced INDX terminal entry".into())
}

struct Entry<'a> {
    bytes: &'a [u8],
    child: u64,
    sequence: u16,
    flags: u16,
    name: Name,
}

fn candidate(bytes: &[u8], parent: u64, slots: usize) -> Option<Entry<'_>> {
    if bytes.len() < 84 {
        return None;
    }
    let (child, sequence) = reference(u64le(bytes, 0));
    let n = usize::from(u16le(bytes, 8));
    let key = usize::from(u16le(bytes, 10));
    let flags = u16le(bytes, 12);
    if child == 0
        || child >= slots as u64
        || sequence == 0
        || flags > 1
        || u16le(bytes, 14) != 0
        || n > bytes.len()
        || key < 68
        || n != (16 + key).next_multiple_of(8) + 8 * usize::from(flags)
    {
        return None;
    }
    let name = filename(&bytes[16..16 + key]).ok()?;
    if name.parent != parent
        || name.parent_seq == 0
        || name.name.contains(['\0', '/', '\\'])
        || matches!(name.name.as_str(), "." | "..")
    {
        return None;
    }
    Some(Entry {
        bytes: &bytes[..n],
        child,
        sequence,
        flags,
        name,
    })
}

fn scan(
    table: &Table,
    b: Buffer,
    block: &mut [u8],
    stats: &mut Summary,
    out: &mut impl Write,
) -> Result<()> {
    let c = &mut stats.counts;
    if b.beyond_size {
        c.beyond_size += 1;
        c.beyond_size_zero += u64::from(block.iter().all(|x| *x == 0));
        return Ok(());
    }
    c.buffers += 1;
    if b.active {
        c.bitmap_active += 1;
    } else {
        c.bitmap_inactive += 1;
        if block.iter().all(|x| *x == 0) {
            c.uninitialized_index_buffers += 1;
            return Ok(());
        }
    }
    let used = restore(block, b.vcn)?;
    c.validated_buffers += 1;
    let start = if b.active { used.end } else { used.start };
    c.index_slack_bytes += (block.len() - start) as u64;
    if block[start..].iter().all(|x| *x == 0) {
        return Ok(());
    }
    c.nonzero_slack_ranges += 1;
    for p in (start..block.len()).step_by(8) {
        let Some(entry) = candidate(&block[p..], b.parent, table.nodes.len()) else {
            continue;
        };
        let child = table.node(entry.child);
        let same_name = child.is_some_and(|r| {
            r.names.iter().any(|n| {
                n.parent == b.parent
                    && n.parent_seq == entry.name.parent_seq
                    && n.name == entry.name.name
            })
        });
        let matches = child.is_some_and(|r| r.sequence == entry.sequence);
        let status = match child {
            Some(r) if r.base == (0, 0) && r.live() => {
                c.live_child += 1;
                if matches {
                    c.live_seq_match += 1;
                } else {
                    c.live_seq_mismatch += 1;
                }
                if same_name {
                    c.live_fullname_match += 1;
                } else {
                    c.live_fullname_mismatch += 1;
                }
                "live"
            }
            Some(r) if !r.live() => {
                c.inactive_child += 1;
                if matches {
                    c.inactive_seq_match += 1;
                } else {
                    c.inactive_seq_mismatch += 1;
                }
                "inactive"
            }
            _ => {
                c.other_child += 1;
                "other"
            }
        };
        let parent_match = b.parent_seq == entry.name.parent_seq;
        if parent_match {
            c.parent_seq_match += 1;
        } else {
            c.parent_seq_mismatch += 1;
        }
        c.hints += 1;
        if b.active {
            c.active_buffer_hints += 1;
        } else {
            c.inactive_buffer_hints += 1;
        }
        let digest = sha(entry.name.name.as_bytes());
        let mut row = json!({
            "parent":b.parent,"parent_seq":entry.name.parent_seq,"parent_seq_now":b.parent_seq,
            "parent_seq_match":parent_match,"vcn":b.vcn,"active":u8::from(b.active),
            "buffer_offset":b.offset,"offset":b.offset+p as u64,"entry_offset":p,
            "length":entry.bytes.len(),"end":used.end,"entry_flags":entry.flags,
            "namespace":entry.name.namespace,"name_sha256":digest,
            "entry_fixed_sha256":sha(entry.bytes),"child":entry.child,"child_seq":entry.sequence,
            "child_status":status,"child_seq_now":child.map(|r|r.sequence),
            "child_flags_now":child.map(|r|r.flags),"child_seq_match":matches,
            "same_name_parent":same_name
        });
        stats.parents.insert(b.parent);
        stats.children.insert(entry.child);
        stats.keys.insert((
            b.parent,
            entry.name.parent_seq,
            entry.child,
            entry.sequence,
            digest,
        ));
        if stats.keys.len() > MAX_KEYS {
            return Err("Too many unique INDX reference keys".into());
        }
        row.sort_all_objects();
        serde_json::to_writer(&mut *out, &row)?;
        out.write_all(b"\n")?;
    }
    Ok(())
}

pub(super) fn inspect(table: &Table, disk: &mut Disk, output: &mut File) -> Result<Value> {
    let g = table.geometry;
    if !g.index_size.is_multiple_of(g.cluster) {
        return Ok(json!({"status":"unsupported","reason":"INDX buffers smaller than a cluster"}));
    }
    let mut stats = Summary::default();
    let mut out = BufWriter::new(output);
    for b in buffers(table, disk, &mut stats.counts)? {
        let mut block = disk.read(b.offset - disk.base, g.index_size as usize)?;
        scan(table, b, &mut block, &mut stats, &mut out).map_err(|e| {
            format!(
                "MFT {} INDX VCN {} at byte {}: {e}",
                b.parent, b.vcn, b.offset
            )
        })?;
    }
    out.flush()?;
    stats.counts.unique_parent_dirs = stats.parents.len();
    stats.counts.unique_child_ids = stats.children.len();
    stats.counts.unique_reference_keys = stats.keys.len();
    Ok(serde_json::to_value(stats.counts)?)
}

#[cfg(test)]
mod tests {
    use super::super::Source;
    use super::*;
    use std::io::{Read, Seek, SeekFrom};
    use tempfile::tempfile;

    fn entry(child: u64, seq: u16, parent_seq: u16) -> [u8; 96] {
        let mut e = [0; 96];
        e[..8].copy_from_slice(&(child | (u64::from(seq) << 48)).to_le_bytes());
        e[8] = 96;
        e[10] = 80;
        e[16..24].copy_from_slice(&(1 | (u64::from(parent_seq) << 48)).to_le_bytes());
        e[80] = 7;
        e[81] = 1;
        for (i, ch) in b"Old.txt".iter().enumerate() {
            e[82 + 2 * i] = *ch;
        }
        e
    }

    fn block(vcn: u64) -> Vec<u8> {
        let mut b = vec![0; 4096];
        b[..4].copy_from_slice(b"INDX");
        b[4] = 40;
        b[6] = 9;
        b[16..24].copy_from_slice(&vcn.to_le_bytes());
        b[24] = 64 - 24;
        b[28] = 176 - 24;
        b[32..36].copy_from_slice(&4072u32.to_le_bytes());
        b[64..160].copy_from_slice(&entry(3, 4, 2));
        b[168] = 16;
        b[172] = 2;
        if vcn == 0 {
            // The filename straddles a USA-protected sector trailer.
            b[424..520].copy_from_slice(&entry(2, 9, 3));
        }
        b[40..42].copy_from_slice(&[0x5a, 0x5b]);
        for i in 1..=8 {
            let end = i * 512;
            b.copy_within(end - 2..end, 40 + 2 * i);
            b.copy_within(40..42, end - 2);
        }
        b
    }

    fn fixture() -> (Table, Disk) {
        let index = Stream {
            name: "$I30".into(),
            size: 8192,
            initialized: 8192,
            runs: vec![
                Run {
                    lcn: Some(8),
                    count: 7,
                },
                Run {
                    lcn: Some(15),
                    count: 17,
                },
            ],
            ..Default::default()
        };
        let bitmap = Stream {
            name: "$I30".into(),
            size: 1,
            initialized: 1,
            resident: Some(vec![1]),
            ..Default::default()
        };
        let root = Record {
            flags: 3,
            sequence: 3,
            index: Some(index),
            bitmap: Some(bitmap),
            ..Default::default()
        };
        let live = Record {
            flags: 1,
            sequence: 9,
            names: vec![Name {
                parent: 1,
                parent_seq: 3,
                namespace: 1,
                name: "Old.txt".into(),
            }],
            ..Default::default()
        };
        let deleted = Record {
            sequence: 5,
            ..Default::default()
        };
        let table = Table {
            geometry: Geometry {
                cluster: 512,
                clusters: 32,
                index_size: 4096,
                record_size: 1024,
                mft_start: 0,
            },
            nodes: vec![None, Some(root), Some(live), Some(deleted)],
            volume: vec![255; 4],
            slots: vec![6],
            mft_runs: vec![],
            mft_sha256: String::new(),
            inactive_hashes: Default::default(),
        };
        let mut raw = tempfile().unwrap();
        raw.seek(SeekFrom::Start(8192)).unwrap();
        raw.write_all(&block(0)).unwrap();
        raw.write_all(&block(8)).unwrap();
        raw.write_all(&[0; 4096]).unwrap();
        (
            table,
            Disk {
                input: Source::Raw(raw),
                base: 4096,
                length: 16384,
            },
        )
    }

    #[test]
    fn distinguishes_live_duplicates_from_stale_free_buffer_references() {
        let (table, mut disk) = fixture();
        let mut out = tempfile().unwrap();
        let counts = inspect(&table, &mut disk, &mut out).unwrap();
        assert_eq!(counts["hints"], 2);
        for key in [
            "active_buffer_hints",
            "inactive_buffer_hints",
            "live_seq_match",
            "inactive_seq_mismatch",
            "parent_seq_mismatch",
            "beyond_size_zero",
        ] {
            assert_eq!(counts[key], 1, "{key}");
        }
        out.rewind().unwrap();
        let mut raw = String::new();
        out.read_to_string(&mut raw).unwrap();
        assert!(!raw.contains("Old.txt"));
        let rows: Vec<Value> = raw
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(rows.len(), 2);
        let live = &rows[0];
        assert_eq!(live["offset"], 8192 + 424);
        assert_eq!(live["same_name_parent"], true);
        assert_eq!(live["name_sha256"], sha(b"Old.txt"));
        assert_eq!(live["entry_fixed_sha256"], sha(&entry(2, 9, 3)));
        let free = &rows[1];
        assert_eq!(free["vcn"], 8);
        assert_eq!(free["offset"], 12288 + 64);
        assert_eq!(free["active"], 0);
        assert_eq!(free["child_status"], "inactive");
        assert_eq!(free["child_seq_match"], false);
        assert_eq!(free["parent_seq_match"], false);
        assert_eq!(disk.read(4096, 4096).unwrap(), block(0));
    }

    #[test]
    fn rejects_torn_records_bad_bounds_and_missing_terminal_markers() {
        for offset in [0, 4, 6, 16, 24, 28, 32, 72, 74, 172, 510, 4095] {
            let mut bytes = block(0);
            bytes[offset] = if offset == 172 { 0 } else { 255 };
            assert!(restore(&mut bytes, 0).is_err(), "offset {offset}");
        }
        assert!(restore(&mut block(8), 1).is_err());
        assert!(restore(&mut [0; 4096], 0).is_err());
    }

    #[test]
    fn rejects_partial_or_malformed_name_hints() {
        let valid = entry(2, 1, 2);
        for n in 0..valid.len() {
            assert!(candidate(&valid[..n], 1, 4).is_none());
        }
        for (pos, value) in [
            (0, 4),
            (6, 0),
            (8, 88),
            (10, 255),
            (12, 2),
            (14, 1),
            (16, 2),
            (22, 0),
            (80, 8),
            (81, 4),
            (82, 0),
            (82, b'/'),
            (83, 0xd8),
        ] {
            let mut invalid = valid;
            invalid[pos] = value;
            assert!(candidate(&invalid, 1, 4).is_none(), "offset {pos}");
        }
        let mut subtree = valid.to_vec();
        subtree[12] = 1;
        subtree[8] = 104;
        subtree.extend_from_slice(&8u64.to_le_bytes());
        assert!(candidate(&subtree, 1, 4).is_some());
    }

    #[test]
    fn rejects_ambiguous_or_incomplete_physical_mappings() {
        fn runs(table: &mut Table) -> &mut Vec<Run> {
            let root = table.nodes[1].as_mut().unwrap();
            &mut root.index.as_mut().unwrap().runs
        }
        let (mut table, mut disk) = fixture();
        let mut out = tempfile().unwrap();
        for lcn in [Some(8), Some(14), None] {
            runs(&mut table)[1].lcn = lcn;
            assert!(inspect(&table, &mut disk, &mut out).is_err());
        }
        *runs(&mut table) = vec![
            Run {
                lcn: Some(8),
                count: 8
            };
            2
        ];
        assert!(inspect(&table, &mut disk, &mut out).is_err());
        runs(&mut table).pop();
        assert!(inspect(&table, &mut disk, &mut out).is_err());
        assert_eq!(out.metadata().unwrap().len(), 0);
        table.geometry.cluster = 8192;
        assert_eq!(
            inspect(&table, &mut disk, &mut out).unwrap()["status"],
            "unsupported"
        );
    }

    #[test]
    fn extension_attributes_require_a_unique_and_current_directory_base() {
        for move_bitmap in [false, true] {
            let (mut table, mut disk) = fixture();
            let base = table.nodes[1].as_mut().unwrap();
            base.attr_list = true;
            let extension = Record {
                flags: 3,
                sequence: 1,
                base: (1, 3),
                index: base.index.take(),
                bitmap: if move_bitmap {
                    base.bitmap.take()
                } else {
                    None
                },
                ..Default::default()
            };
            table.nodes.push(Some(extension));
            let mut counts = Counts::default();
            let work = buffers(&table, &mut disk, &mut counts).unwrap();
            assert!(work.iter().all(|b| b.parent == 1 && b.parent_seq == 3));
            assert_eq!(counts.extension_records_with_i30, 1);
            assert_eq!(counts.live_directories, 1);
            assert_eq!(counts.directories_with_index_allocation, 1);
            for reference in [(1, 0), (1, 4), (2, 9), (4, 1), (5, 1)] {
                table.nodes[4].as_mut().unwrap().base = reference;
                assert!(attributes(&table, &mut counts).is_err());
            }
            table.nodes[4].as_mut().unwrap().base = (1, 3);
            table.nodes[1].as_mut().unwrap().attr_list = false;
            assert!(attributes(&table, &mut counts).is_err());
            table.nodes[1].as_mut().unwrap().attr_list = true;
            table.nodes[4].as_mut().unwrap().index.as_mut().unwrap().low = 1;
            assert!(attributes(&table, &mut counts).is_err());
            table.nodes[4].as_mut().unwrap().index.as_mut().unwrap().low = 0;
            table.nodes.push(Some(Record {
                flags: 3,
                sequence: 1,
                base: (1, 3),
                bitmap: Some(Stream {
                    name: "$I30".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }));
            assert!(attributes(&table, &mut counts).is_err());
        }
    }

    #[test]
    fn honors_bitmap_and_propagates_read_and_write_failures() {
        let (mut table, mut disk) = fixture();
        let mut stats = Summary::default();
        let mut work = buffers(&table, &mut disk, &mut stats.counts).unwrap();
        let mut bytes = vec![0; 4096];
        let mut out = Vec::new();
        scan(&table, work[1], &mut bytes, &mut stats, &mut out).unwrap();
        assert_eq!(stats.counts.uninitialized_index_buffers, 1);
        work[1].active = true;
        assert!(scan(&table, work[1], &mut bytes, &mut stats, &mut out).is_err());
        assert!(out.is_empty());
        let mut short_writer: &mut [u8] = &mut [];
        assert!(scan(
            &table,
            work[0],
            &mut block(0),
            &mut stats,
            &mut short_writer
        )
        .is_err());
        disk.length = 8191;
        let mut ledger = tempfile().unwrap();
        assert!(inspect(&table, &mut disk, &mut ledger).is_err());
        let root = table.nodes[1].as_mut().unwrap();
        root.index.as_mut().unwrap().initialized = 4095;
        assert!(buffers(&table, &mut disk, &mut stats.counts).is_err());
        let root = table.nodes[1].as_mut().unwrap();
        root.index.as_mut().unwrap().initialized = 8192;
        root.bitmap = None;
        assert!(buffers(&table, &mut disk, &mut stats.counts).is_err());
    }
}
