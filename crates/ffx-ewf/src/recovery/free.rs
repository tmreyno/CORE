use super::*;
use ntfs::{bit, Table};
use ring::digest::{Context, SHA256};
use std::collections::BTreeMap;

/// Scan free clusters in physical order. Padding bits and the incomplete
/// cluster at the end of the volume are outside the allocation domain.
pub(super) fn inspect(table: &Table, disk: &mut Disk, root: &Path, query: &[u8]) -> Result<Value> {
    let mut scanner = scan::Scanner::new(query)?;
    let mut ranges = File::create_new(root.join("ranges.tsv"))?;
    let mut hits = File::create_new(root.join("hits.jsonl"))?;
    let mut total = Context::new(&SHA256);
    let g = table.geometry;
    let zero = vec![0; 4 << 20];
    let mut found = Vec::new();
    let mut emit = |offset, length, kind: &str| -> std::result::Result<(), String> {
        if found.len() >= 1_000_000 {
            return Err("More than one million search results".into());
        }
        found.push((offset, length, kind.to_owned()));
        Ok(())
    };
    let mut cursor = 0;
    let mut bytes = 0;
    let mut extents = 0;
    let mut nonzero = 0;
    while cursor < g.clusters {
        if bit(&table.volume, cursor) {
            cursor += 1;
            continue;
        }
        let start = cursor * g.cluster;
        while cursor < g.clusters && !bit(&table.volume, cursor) {
            cursor += 1;
        }
        let end = cursor * g.cluster;
        let mut at = start;
        let mut range = Context::new(&SHA256);
        let mut nz = 0;
        while at < end {
            let n = (end - at).min(zero.len() as u64) as usize;
            let b = disk.read(at, n)?;
            total.update(&b);
            range.update(&b);
            scanner.push(disk.base + at, &b, &mut emit)?;
            if b != zero[..n] {
                nz += b
                    .chunks_exact(g.cluster as usize)
                    .filter(|c| **c != zero[..g.cluster as usize])
                    .count();
            }
            at += n as u64;
            bytes += n as u64;
            if bytes % (4u64 << 30) < n as u64 {
                eprintln!("Read {bytes} unallocated bytes");
            }
        }
        nonzero += nz;
        extents += 1;
        writeln!(
            ranges,
            "{}\t{}\t{}\t{nz}",
            disk.base + start,
            end - start,
            hex::encode(range.finish())
        )?;
    }
    scanner.finish(&mut emit)?;
    found.sort_unstable();
    let mut counts = BTreeMap::new();
    for (offset, length, kind) in found {
        let digest = if kind == "png" {
            let b = disk.read(offset - disk.base, usize::try_from(length)?)?;
            Some(output::object(root, &b)?)
        } else {
            None
        };
        row(
            &mut hits,
            json!({"kind":kind,"offset":offset,"length":length,"sha256":digest}),
        )?;
        *counts.entry(kind).or_insert(0u64) += 1;
    }
    Ok(
        json!({"bytes":bytes,"clusters":bytes/g.cluster,"extents":extents,"nonzero_clusters":nonzero,
 "sha256":hex::encode(total.finish()),"matches":counts,"query_sha256":sha(query),"query_length":query.len()}),
    )
}
