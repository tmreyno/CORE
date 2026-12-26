use super::*;
use crate::vfs::VirtualFileSystem;
use std::{
    collections::HashSet,
    fs::{self, FileTimes},
    io::BufWriter,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn system_time(ns: i64) -> SystemTime {
    let d = Duration::from_nanos(ns.unsigned_abs());
    if ns < 0 {
        UNIX_EPOCH - d
    } else {
        UNIX_EPOCH + d
    }
}

fn leaf(name: &str, parent: &Path) -> String {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
    ) || (stem.starts_with("COM") || stem.starts_with("LPT"))
        && stem[3..].chars().count() == 1
        && stem.ends_with([
            '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
        ]);
    if name.is_empty()
        || name.len() > 200
        || name.starts_with('~')
        || name.ends_with([' ', '.'])
        || reserved
        || name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        || parent.join(name).symlink_metadata().is_ok()
    {
        format!("~{:x}", Sha256::digest(name.as_bytes()))
    } else {
        name.to_string()
    }
}

fn err(e: std::io::Error) -> String {
    e.to_string()
}

/// Export into a fresh private directory. Only the final manifest indicates completion.
/// Preserve MFT identities across aliases and keep named streams separate on every host.
pub fn export_ntfs_tree(
    image: &dyn VirtualFileSystem,
    root: &str,
    parent: &Path,
    cancelled: impl Fn() -> bool,
) -> Result<PathBuf, String> {
    if !image.getattr(root).map_err(|e| e.to_string())?.is_directory {
        return Err("Expected a directory".into());
    }
    export_ntfs_selection(image, root, parent, None, None, cancelled, |_| {}).map(|s| s.directory)
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExportStatus {
    pub directory: PathBuf,
    pub entries: u64,
    pub streams: u64,
    pub bytes: u64,
    pub manifest_sha256: Option<String>,
}

/// None selects all streams. Some("") explicitly selects the unnamed stream.
pub fn export_ntfs_selection(
    image: &dyn VirtualFileSystem,
    root: &str,
    parent: &Path,
    container: Option<&str>,
    selected: Option<&str>,
    cancelled: impl Fn() -> bool,
    mut progress: impl FnMut(&ExportStatus),
) -> Result<ExportStatus, String> {
    if root != crate::vfs::normalize_path(root) {
        return Err("Expected a canonical directory path".into());
    }
    let attr = image.getattr(root).map_err(|e| e.to_string())?;
    if (attr.is_directory && selected.is_some())
        || attr.ntfs.as_ref().is_some_and(|m| m.reparse_point)
    {
        return Err("Expected a directory without a reparse point".into());
    }
    let mut builder = tempfile::Builder::new();
    builder.prefix("core-export-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let dir = builder.tempdir_in(parent).map_err(err)?;
    let base = dir.path();
    let data = base.join("tree");
    let ads = base.join("streams");
    fs::create_dir(&data).map_err(err)?;
    fs::create_dir(&ads).map_err(err)?;
    let partial = base.join("manifest.partial");
    let mut log = BufWriter::new(fs::File::create_new(&partial).map_err(err)?);
    let mut status = ExportStatus {
        directory: base.to_owned(),
        entries: 0,
        streams: 0,
        bytes: 0,
        manifest_sha256: None,
    };
    progress(&status);
    let mut last = std::time::Instant::now();
    let mut single = None;
    let start = if attr.is_directory {
        root
    } else {
        let (dir, name) = root.rsplit_once('/').ok_or("Missing file name")?;
        let mut entry = crate::vfs::DirEntry::new(name, false);
        entry.inode = attr.inode;
        single = Some(entry);
        dir
    };
    let mut stack = vec![(start.to_owned(), data)];
    let mut seen = HashSet::new();
    let mut count = 0u64;
    while let Some((path, host)) = stack.pop() {
        if cancelled() {
            return Err("Export cancelled".into());
        }
        let mut entries = if let Some(entry) = single.take() {
            vec![entry]
        } else {
            image.readdir(&path).map_err(|e| e.to_string())?
        };
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let mut unique = HashSet::new();
        for e in entries {
            if cancelled() {
                return Err("Export cancelled".into());
            }
            let source = format!("{}/{}", path.trim_end_matches('/'), e.name);
            if e.name.contains(['/', '\0', '\u{fffd}'])
                || e.name.is_empty()
                || source != crate::vfs::normalize_path(&source)
                || !unique.insert(e.name.clone())
            {
                return Err("Ambiguous NTFS entry name".into());
            }
            let a = image.getattr(&source).map_err(|e| e.to_string())?;
            let m = a.ntfs.as_ref().ok_or("Missing NTFS metadata")?;
            if a.inode != e.inode
                || m.record != a.inode
                || a.is_directory != e.is_directory
                || m.reparse_point
            {
                return Err(format!(
                    "Inconsistent entry or unsupported reparse point at record {}",
                    e.inode
                ));
            }
            let dest = host.join(leaf(&e.name, &host));
            if e.is_directory {
                if !seen.insert((m.record, m.sequence)) {
                    return Err("Repeated NTFS directory".into());
                }
                fs::create_dir(&dest).map_err(err)?;
                stack.push((source.clone(), dest.clone()));
            }
            let mut times = FileTimes::new();
            if let Some(t) = a.modified {
                times = times.set_modified(system_time(t));
            }
            if let Some(t) = a.accessed {
                times = times.set_accessed(system_time(t));
            }
            let mut outputs = Vec::new();
            let mut names = HashSet::new();
            for stream in &m.streams {
                if !names.insert(stream.name.as_str()) || stream.name.contains('\u{fffd}') {
                    return Err("Ambiguous NTFS stream name".into());
                }
                if selected.is_some_and(|name| name != stream.name) {
                    continue;
                }
                let out = if stream.name.is_empty() {
                    if e.is_directory || stream.size != a.size {
                        return Err("Invalid default stream".into());
                    }
                    dest.clone()
                } else {
                    ads.join(format!("{}-{}", count, outputs.len()))
                };
                let receipt = export_with_times(
                    &out,
                    stream.size,
                    Some(times),
                    |o, n| {
                        if last.elapsed().as_millis() >= 150 {
                            let mut snapshot = status.clone();
                            snapshot.bytes += o;
                            progress(&snapshot);
                            last = std::time::Instant::now();
                        }
                        image
                            .read_stream(&source, &stream.name, o, n)
                            .map_err(|e| e.to_string())
                    },
                    &cancelled,
                )?;
                status.bytes = status
                    .bytes
                    .checked_add(receipt.size)
                    .ok_or("Byte count overflow")?;
                status.streams += 1;
                outputs.push(serde_json::json!({"stream":stream.name,"path":out.strip_prefix(base).unwrap(),"receipt":receipt}));
            }
            if !e.is_directory && !names.contains("") {
                return Err("Missing NTFS default stream".into());
            }
            if selected.is_some() && outputs.is_empty() {
                return Err("Selected NTFS stream not found".into());
            }
            let row = serde_json::json!({"source":source,"path":dest.strip_prefix(base).unwrap(),"directory":e.is_directory,"metadata":m,"outputs":outputs});
            writeln!(log, "{row}").map_err(err)?;
            count += 1;
            status.entries = count;
            if last.elapsed().as_millis() >= 150 {
                progress(&status);
                last = std::time::Instant::now();
            }
        }
    }
    log.flush().map_err(err)?;
    log.get_ref().sync_all().map_err(err)?;
    drop(log);
    if cancelled() {
        return Err("Export cancelled".into());
    }
    let mut hash = Sha256::new();
    let mut manifest = fs::File::open(&partial).map_err(err)?;
    let mut block = vec![0; 1024 * 1024];
    loop {
        if cancelled() {
            return Err("Export cancelled".into());
        }
        let n = manifest.read(&mut block).map_err(err)?;
        if n == 0 {
            break;
        }
        hash.update(&block[..n]);
    }
    drop(manifest);
    let digest = hex::encode(hash.finalize());
    let mut report = fs::File::create_new(base.join("Export report.txt")).map_err(err)?;
    let scope = match selected {
        None => "All streams",
        Some("") => "Default stream",
        Some(name) => name,
    };
    writeln!(report,"CORE forensic export\n\nContainer  {:?}\nSource  {:?}\nSelection  {:?}\nEntries  {}\nStreams  {}\nLogical bytes  {}\nManifest SHA-256  {}\n\nCORE compared every staged stream with the source bytes by length and SHA-256. Confirm manifest.jsonl exists and matches this digest before relying on the export. A partial manifest indicates an interrupted export.",container.unwrap_or("unspecified"),root,scope,count,status.streams,status.bytes,digest).map_err(err)?;
    report.sync_all().map_err(err)?;
    if cancelled() {
        return Err("Export cancelled".into());
    }
    fs::rename(partial, base.join("manifest.jsonl")).map_err(err)?;
    status.directory = dir.keep();
    status.manifest_sha256 = Some(digest);
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filesystem::ntfs_driver::{NtfsMetadata, NtfsStream};
    use crate::vfs::{DirEntry, FileAttr, VfsError};

    struct StreamFixture;
    impl VirtualFileSystem for StreamFixture {
        fn getattr(&self, path: &str) -> Result<FileAttr, VfsError> {
            if path == "/" {
                return Ok(FileAttr::directory());
            }
            assert_eq!(path, "/note");
            let mut attr = FileAttr::file(4);
            attr.inode = 42;
            attr.ntfs = Some(Box::new(NtfsMetadata {
                record: 42,
                sequence: 1,
                reference_count: 1,
                standard_information: None,
                file_name: None,
                namespace: None,
                reparse_point: false,
                streams: ["", "Zone.Identifier"]
                    .into_iter()
                    .map(|name| NtfsStream {
                        name: name.into(),
                        size: 4,
                        resident: true,
                        allocated_bytes: None,
                    })
                    .collect(),
            }));
            Ok(attr)
        }
        fn readdir(&self, path: &str) -> Result<Vec<DirEntry>, VfsError> {
            assert_eq!(path, "/");
            Ok(vec![DirEntry::new("note", false).with_inode(42)])
        }
        fn read(&self, _: &str, _: u64, _: usize) -> Result<Vec<u8>, VfsError> {
            panic!("export must select a stream explicitly")
        }
        fn read_stream(
            &self,
            path: &str,
            name: &str,
            offset: u64,
            size: usize,
        ) -> Result<Vec<u8>, VfsError> {
            assert_eq!((path, offset, size), ("/note", 0, 4));
            Ok(match name {
                "" => b"body".to_vec(),
                "Zone.Identifier" => b"zone".to_vec(),
                _ => panic!("unexpected stream"),
            })
        }
    }

    #[test]
    fn exports_distinct_streams_and_verifies_the_manifest() {
        let dir = tempfile::tempdir().unwrap();
        for (root, selection) in [("/", None), ("/note", Some("Zone.Identifier"))] {
            let status = export_ntfs_selection(
                &StreamFixture,
                root,
                dir.path(),
                None,
                selection,
                || false,
                |_| {},
            )
            .unwrap();
            assert_eq!(status.entries, 1);
            assert_eq!(status.streams, if selection.is_some() { 1 } else { 2 });
            assert_eq!(status.bytes, status.streams * 4);
            let base = status.directory;
            assert_eq!(base.join("tree/note").exists(), selection.is_none());
            assert!(!base.join("manifest.partial").exists());
            let manifest = fs::read(base.join("manifest.jsonl")).unwrap();
            assert_eq!(
                status.manifest_sha256.unwrap(),
                hex::encode(Sha256::digest(&manifest))
            );
            let row: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
            let outputs = row["outputs"].as_array().unwrap();
            assert_eq!(outputs.len() as u64, status.streams);
            for output in outputs {
                let expected = if output["stream"] == "" {
                    b"body"
                } else {
                    b"zone"
                };
                assert_eq!(
                    fs::read(base.join(output["path"].as_str().unwrap())).unwrap(),
                    expected
                );
                assert_eq!(
                    output["receipt"]["sha256"],
                    hex::encode(Sha256::digest(expected))
                );
            }
        }
    }

    #[test]
    fn unsafe_or_excessive_components_use_disjoint_names() {
        let dir = tempfile::tempdir().unwrap();
        let mut mapped = HashSet::new();
        for name in [
            "",
            ".",
            "..",
            "../escape",
            "/absolute",
            "foo:stream",
            "x\\y",
            "CON.txt",
            "Lpt1",
            "a.",
            "a ",
            "~prefixed",
            &"λ".repeat(150),
        ] {
            let result = leaf(name, dir.path());
            assert!(result.starts_with('~'));
            assert_eq!(result.len(), 65);
            assert!(mapped.insert(result));
        }
        assert_eq!(leaf("café.txt", dir.path()), "café.txt");
    }
    #[test]
    fn existing_child_is_never_reused() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("child"), b"original").unwrap();
        assert_ne!(leaf("child", dir.path()), "child");
        assert_eq!(fs::read(dir.path().join("child")).unwrap(), b"original");
    }
    #[test]
    fn timestamps_on_either_side_of_epoch() {
        assert_eq!(
            system_time(-100) + Duration::from_nanos(200),
            system_time(100)
        );
    }
}
