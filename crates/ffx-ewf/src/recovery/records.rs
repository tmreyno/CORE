use super::*;
use ntfs::{bit, Name, Record, Stream, Table};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

type Names<'a> = HashMap<(u64, u16, &'a str), Vec<(u64, u16)>>;
fn resolve(table: &Table, id: u64, start: &Name) -> (&'static str, Option<String>) {
    let mut seen = HashSet::from([id]);
    let mut parts = Vec::new();
    let mut name = start;
    let mut tentative = false;
    loop {
        if matches!(name.name.as_str(), "." | "..") || name.name.contains(['/', '\\', '\0', ':']) {
            return ("unsafe", None);
        }
        parts.push(name.name.as_str());
        if !seen.insert(name.parent) {
            return ("cycle", None);
        }
        if seen.len() > 1024 {
            return ("depth_limit", None);
        }
        let Some(parent) = table.node(name.parent) else {
            return ("missing", None);
        };
        if !parent.directory() || name.parent_seq == 0 || parent.sequence != name.parent_seq {
            return ("stale", None);
        }
        tentative |= !parent.live();
        if name.parent == 5 {
            parts.reverse();
            return (
                if tentative { "tentative" } else { "resolved" },
                Some(parts.join("/")),
            );
        }
        let mut names = parent.names.iter().filter(|n| n.namespace != 2);
        let Some(first) = names.next() else {
            return ("missing", None);
        };
        if names.next().is_some() {
            return ("ambiguous", None);
        }
        name = first;
    }
}

fn position(table: &Table, id: u64) -> Result<u64> {
    let g = table.geometry;
    let mut skip = id * g.record_size;
    for run in &table.mft_runs {
        if skip < run.count * g.cluster {
            return Ok(run.lcn.ok_or("Sparse MFT")? * g.cluster + skip);
        }
        skip -= run.count * g.cluster;
    }
    Err("MFT offset unmapped".into())
}

#[derive(Serialize)]
struct Piece {
    logical: u64,
    length: u64,
    offset: Option<u64>,
    kind: &'static str,
    sha256: Option<String>,
}

fn plan(table: &Table, base: u64, s: &Stream, live: bool) -> Result<Vec<Piece>> {
    if s.size == 0 {
        return Ok(vec![]);
    }
    if s.resident.is_some() {
        return Ok(vec![Piece {
            logical: 0,
            length: s.size,
            kind: "resident",
            offset: None,
            sha256: None,
        }]);
    }
    let mut logical = 0;
    let mut pieces: Vec<Piece> = Vec::new();
    let cluster = table.geometry.cluster;
    'runs: for r in &s.runs {
        for i in 0..r.count {
            if logical >= s.initialized {
                break 'runs;
            }
            let length = cluster.min(s.initialized - logical);
            let (kind, offset) = if let Some(lcn) = r.lcn {
                let allocated = bit(&table.volume, lcn + i);
                if live && !allocated {
                    return Err("Live DATA points to a free cluster".into());
                }
                (
                    if live {
                        "allocated"
                    } else if allocated {
                        "reallocated"
                    } else {
                        "free"
                    },
                    Some(base + (lcn + i) * cluster),
                )
            } else {
                ("sparse", None)
            };
            if let Some(prev) = pieces
                .last_mut()
                .filter(|p| p.kind == kind && p.offset.map(|o| o + p.length) == offset)
            {
                prev.length += length;
            } else {
                pieces.push(Piece {
                    logical,
                    length,
                    kind,
                    offset,
                    sha256: None,
                });
            }
            logical += length;
        }
    }
    if logical != s.initialized {
        return Err("Incomplete data mapping".into());
    }
    if s.size > logical {
        pieces.push(Piece {
            logical,
            length: s.size - logical,
            kind: "uninitialized",
            offset: None,
            sha256: None,
        });
    }
    Ok(pieces)
}

fn stream(
    table: &Table,
    disk: &mut Disk,
    root: &Path,
    id: u64,
    node: &Record,
    s: &Stream,
    kind: &str,
) -> Result<Value> {
    let live = node.live();
    let mut result = json!({"id":id,"seq":node.sequence,"live":live,"kind":kind,"instance":s.id,"name":s.name,
 "resident":s.resident.is_some(),"runs":s.runs,"size":s.size,"initialized":s.initialized,"flags":s.flags,
 "lowest_vcn":s.low,"status":"unsupported","sha256":null,"pieces":[]});
    // Never assign extension records to the wrong base or treat compressed / encrypted data as plaintext.
    let issue = if !s.plain() {
        "encoding_or_continuation"
    } else if node.base != (0, 0) || node.attr_list {
        "attribute_list"
    } else if live
        && kind == "system"
        && !s.runs.is_empty()
        && s.runs.iter().all(|r| r.lcn.is_none())
    {
        "sparse_system_stream"
    } else if s.size > 256 << 20 {
        "stream_limit"
    } else {
        ""
    };
    if !issue.is_empty() {
        result["reason"] = json!(issue);
        return Ok(result);
    }

    let mut pieces = plan(table, disk.base, s, live)?;
    let partial = pieces.iter().any(|p| p.kind == "reallocated");
    let mut full = Vec::new();
    let mut available = 0;
    for p in &mut pieces {
        let n = p.length as usize;
        let bytes = match p.kind {
            "reallocated" => continue,
            "resident" => s.resident.clone().ok_or("Missing resident bytes")?,
            "sparse" | "uninitialized" => vec![0; n],
            _ => disk.read(p.offset.ok_or("Missing physical offset")? - disk.base, n)?,
        };
        if bytes.len() != n {
            return Err("Short stream read".into());
        }
        available += p.length;
        if partial {
            p.sha256 = Some(output::object(root, &bytes)?);
        } else {
            full.extend_from_slice(&bytes);
        }
    }
    let status = if partial {
        if available == 0 {
            "reallocated"
        } else {
            "partial"
        }
    } else {
        if available != s.size {
            return Err("Short recovery".into());
        }
        let digest = if live && kind == "system" {
            sha(&full)
        } else {
            output::object(root, &full)?
        };
        result["sha256"] = json!(digest);
        if live {
            "live"
        } else if s.size == 0 {
            "empty"
        } else if s.resident.is_some() {
            "resident"
        } else {
            "candidate"
        }
    };
    result["status"] = json!(status);
    result["available"] = json!(available);
    result["pieces"] = json!(pieces);
    Ok(result)
}

fn tail(table: &Table, s: &Stream) -> Result<Option<(u64, u64)>> {
    let c = table.geometry.cluster;
    let mut vcn = s.size / c;
    for r in &s.runs {
        if vcn < r.count {
            return Ok(r
                .lcn
                .map(|lcn| ((lcn + vcn) * c + s.size % c, c - s.size % c)));
        }
        vcn -= r.count;
    }
    Err("Unmapped file tail".into())
}

// NTFS reserves the first 16 slots and stores additional metadata below $Extend.
fn system_record(table: &Table, id: u64, node: &Record) -> bool {
    if id < 16 {
        return true;
    }
    let mut stack = vec![node];
    let mut seen = HashSet::new();
    while let Some(item) = stack.pop() {
        for n in &item.names {
            if n.parent == 5 {
                continue;
            }
            if let Some(p) = table
                .node(n.parent)
                .filter(|p| p.live() && p.directory() && p.sequence == n.parent_seq)
            {
                if n.parent == 11 {
                    return true;
                }
                if seen.insert(n.parent) {
                    stack.push(p);
                }
            }
        }
    }
    false
}

fn candidate(node: &Record) -> bool {
    !node.live()
        && (!node.names.is_empty()
            || !node.data.is_empty()
            || node.directory()
            || node.base != (0, 0))
}

pub(super) fn inspect(table: &Table, disk: &mut Disk, root: &Path) -> Result<Value> {
    let mut records = File::create_new(root.join("records.jsonl"))?;
    let mut streams = File::create_new(root.join("streams.jsonl"))?;
    let mut slack = File::create_new(root.join("slack.jsonl"))?;
    let mut packed = File::create_new(root.join("slack.bin"))?;
    let mut exclusions = File::create_new(root.join("exclusions.jsonl"))?;
    let mut counts = BTreeMap::new();
    let mut output_offset = 0;
    let mut targets = Names::new();
    for node in table.nodes.iter().flatten().filter(|n| candidate(n)) {
        for name in &node.names {
            targets
                .entry((name.parent, name.parent_seq, name.name.as_str()))
                .or_default();
        }
    }
    for (id, node) in table.nodes.iter().enumerate() {
        let Some(node) = node.as_ref().filter(|n| n.live()) else {
            continue;
        };
        for n in &node.names {
            if let Some(v) = targets.get_mut(&(n.parent, n.parent_seq, &n.name)) {
                v.push((id as u64, node.sequence));
            }
        }
    }
    for (idx, node) in table.nodes.iter().enumerate() {
        let Some(node) = node else {
            *counts
                .entry("uninitialized_slots".to_owned())
                .or_insert(0u64) += 1;
            continue;
        };
        let id = idx as u64;
        let kind = if !node.data.is_empty() && system_record(table, id, node) {
            "system"
        } else {
            "user"
        };
        if !node.live() {
            if !candidate(node) {
                *counts.entry("unused_slots".into()).or_default() += 1;
                continue;
            }
            *counts
                .entry(if node.directory() {
                    "inactive_directories".into()
                } else {
                    "inactive_files".into()
                })
                .or_default() += 1;
            let mut names = Vec::new();
            for name in &node.names {
                let mut value = serde_json::to_value(name)?;
                let (status, path) = resolve(table, id, name);
                value["status"] = json!(status);
                value["path"] = json!(path);
                let matches = &targets[&(name.parent, name.parent_seq, name.name.as_str())];
                if !matches.is_empty() {
                    *counts.entry("live_name_collisions".into()).or_default() += 1;
                }
                value["live_matches"] = json!(matches);
                names.push(value);
            }
            let hashes = &table.inactive_hashes[&id];
            row(
                &mut records,
                json!({"id":id,"seq":node.sequence,"flags":node.flags,"links":node.links,
   "record_offset":disk.base+position(table,id)?,"record_sha256":hashes.0,"fixed_sha256":hashes.1,
   "logical_mft_offset":id*table.geometry.record_size,"base_reference":node.base,"attribute_list":node.attr_list,"names":names}),
            )?;
        } else {
            *counts.entry("live_records".into()).or_default() += 1;
        }
        for s in &node.data {
            if !node.live() || !s.name.is_empty() {
                let result = stream(table, disk, root, id, node, s, kind)?;
                let key = format!(
                    "{kind}_{}",
                    result["status"].as_str().ok_or("Missing stream status")?
                );
                *counts.entry(key).or_default() += 1;
                row(&mut streams, result)?;
            }
            if !node.live() || s.resident.is_some() {
                continue;
            }
            if !s.plain() || node.base != (0, 0) || node.attr_list {
                *counts.entry("slack_exclusions".into()).or_default() += 1;
                row(
                    &mut exclusions,
                    json!({"scope":"slack","id":id,"instance":s.id,"reason":"encoding_or_extension"}),
                )?;
                continue;
            }
            if s.size.is_multiple_of(table.geometry.cluster) {
                continue;
            }
            let Some((at, n)) = tail(table, s)? else {
                continue;
            };
            let b = disk.read(at, n as usize)?;
            packed.write_all(&b)?;
            row(
                &mut slack,
                json!({"id":id,"seq":node.sequence,"instance":s.id,"name":s.name,"size":s.size,"kind":kind,
   "offset":disk.base+at,"length":n,"output_offset":output_offset,"sha256":sha(&b),"nonzero":b.iter().filter(|v|**v!=0).count()}),
            )?;
            output_offset += n;
            *counts.entry(format!("{kind}_slack_ranges")).or_default() += 1;
            *counts.entry(format!("{kind}_slack_bytes")).or_default() += n;
        }
    }
    Ok(json!(counts))
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;
