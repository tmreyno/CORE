//! A single read-only EWF walk. No evidence path is used as a host filename.
//! The caller owns a private, disposable staging directory.
use ffx_common::vfs::VirtualFileSystem;
use ffx_ewf::EwfVfs;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Serialize, Deserialize)]
pub(super) struct Source {
    pub path: String,
    pub parent: u64,
    pub mft: u64,
    pub seq: u16,
    pub si: Option<[u64; 4]>,
    pub name: Option<[u64; 4]>,
    pub family: String,
    pub digest: String,
    pub sidecars: Vec<(String, String)>,
}

pub(super) fn segments(image: &str) -> Result<Vec<String>> {
    if !image.to_ascii_lowercase().ends_with(".e01") {
        return Err("Select the first E01 segment".into());
    }
    ffx_ewf::get_segment_paths(image)?
        .iter()
        .map(|path| {
            let mut hash = Sha256::new();
            std::io::copy(&mut File::open(path)?, &mut hash)?;
            Ok(hex::encode(hash.finalize()))
        })
        .collect()
}

fn stage(vfs: &EwfVfs, path: &str, size: u64, dest: &Path) -> Result<String> {
    let mut output = BufWriter::new(File::create_new(dest)?);
    let mut hash = Sha256::new();
    let mut at = 0;
    while at < size {
        let n = (size - at).min(1024 * 1024) as usize;
        let data = vfs.read(path, at, n)?;
        if data.len() != n {
            return Err("Short artifact read".into());
        }
        output.write_all(&data)?;
        hash.update(&data);
        at += n as u64;
    }
    output.flush()?;
    Ok(hex::encode(hash.finalize()))
}

pub(super) struct Receipt {
    pub segments: Vec<String>,
    pub count: i64,
    pub digest: String,
}

pub(super) fn walk(image: &str, root: &str, dir: &Path) -> Result<Receipt> {
    let mut digest = Sha256::new();
    if !root.starts_with("/Partition") || !root.ends_with("_NTFS") || root[1..].contains('/') {
        return Err("Select an NTFS volume root such as /Partition2_NTFS".into());
    }
    let before = segments(image)?;
    let vfs = EwfVfs::open_filesystem(image)?;
    let mut out = BufWriter::new(File::create_new(dir.join("sources"))?);
    let mut count = 0u64;
    let mut stack = vec![(5, root.to_owned())];
    let mut seen = HashSet::new();
    while let Some((parent, folder)) = stack.pop() {
        if !seen.insert(parent) {
            return Err("Ambiguous directory ancestry".into());
        }
        let mut entries = vfs.readdir(&folder)?;
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        // Use the actual directory listing to distinguish absent sidecars
        // from unreadable ones. Never implicitly open a live -shm.
        let mut companions = HashMap::new();
        for entry in &entries {
            let name = entry.name.to_ascii_lowercase();
            if (name.ends_with("-wal") || name.ends_with("-journal"))
                && companions.insert(name, &entry.name).is_some()
            {
                return Err("Ambiguous SQLite sidecar".into());
            }
        }
        for entry in &entries {
            if entry.name.contains('/') || matches!(entry.name.as_str(), "" | "." | "..") {
                return Err("Invalid VFS path component".into());
            }
            let path = format!("{folder}/{}", entry.name);
            let attr = vfs.getattr(&path)?;
            let meta = attr.ntfs.as_ref().ok_or("Missing NTFS metadata")?;
            if attr.inode != entry.inode
                || attr.is_directory != entry.is_directory
                || meta.record != entry.inode
            {
                return Err("Inconsistent NTFS identity".into());
            }
            count += 1;
            let times = |t: &ffx_common::filesystem::ntfs_driver::NtfsTimes| {
                [t.created, t.modified, t.accessed, t.changed]
            };
            let mut source = Source {
                path,
                parent,
                mft: meta.record,
                seq: meta.sequence,
                si: meta.standard_information.as_ref().map(times),
                name: meta.file_name.as_ref().map(times),
                family: String::new(),
                digest: String::new(),
                sidecars: Vec::new(),
            };
            if attr.is_directory {
                if !meta.reparse_point {
                    stack.push((entry.inode, source.path.clone()));
                }
            } else if attr.size >= 4 {
                let n = attr.size.min(16) as usize;
                let head = vfs.read(&source.path, 0, n)?;
                if head.len() != n {
                    return Err("Short signature read".into());
                }
                let family = if head.starts_with(b"regf") {
                    "registry"
                } else if head.starts_with(b"ElfFile\0") {
                    "evtx"
                } else if head.starts_with(b"SQLite format 3\0") {
                    "sqlite"
                } else {
                    ""
                };
                if !family.is_empty() {
                    source.family = family.to_owned();
                    source.digest =
                        stage(&vfs, &source.path, attr.size, &dir.join(count.to_string()))?;
                    if family == "sqlite" {
                        for suffix in ["-wal", "-journal"] {
                            let key = format!("{}{suffix}", entry.name.to_ascii_lowercase());
                            if let Some(name) = companions.get(&key) {
                                let from = format!("{folder}/{name}");
                                let a = vfs.getattr(&from)?;
                                if a.is_directory {
                                    return Err("Invalid SQLite companion".into());
                                }
                                let digest = stage(
                                    &vfs,
                                    &from,
                                    a.size,
                                    &dir.join(format!("{count}{suffix}")),
                                )?;
                                source.sidecars.push((from, digest));
                            }
                        }
                    }
                }
            }
            let mut line = serde_json::to_vec(&source)?;
            line.push(b'\n');
            digest.update(&line);
            out.write_all(&line)?;
            if count.is_multiple_of(50_000) {
                eprintln!("Scanned {count} NTFS entries");
            }
        }
    }
    out.flush()?;
    drop(vfs);
    if count == 0 || before != segments(image)? {
        return Err("Empty volume or segment set changed during read".into());
    }
    Ok(Receipt {
        segments: before,
        count: i64::try_from(count)?,
        digest: hex::encode(digest.finalize()),
    })
}
