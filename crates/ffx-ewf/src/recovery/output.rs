//! Keep files private while building. A published manifest is the final step.
//! Verification requires a digest supplied separately by the examiner.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::io::BufRead;
use std::io::BufReader;

fn file_info(path: &Path) -> Result<Value> {
    let md = path.symlink_metadata()?;
    if !md.is_file() {
        return Err("Expected a regular file".into());
    }
    let mut f = BufReader::with_capacity(1 << 20, File::open(path)?);
    let mut hash = Sha256::new();
    let n = std::io::copy(&mut f, &mut hash)?;
    if n != md.len() {
        return Err("File size changed while hashing".into());
    }
    Ok(json!({"sha256":hex::encode(hash.finalize()),"bytes":n}))
}

pub(super) fn baseline(format: &str, path: &str) -> Result<Value> {
    let paths = if format == "e01" {
        crate::get_segment_paths(path)?
    } else {
        vec![PathBuf::from(path)]
    };
    if paths.is_empty() {
        return Err("No source files".into());
    }
    let items = paths
        .iter()
        .map(|p| file_info(p))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!(items))
}

pub(super) fn object(root: &Path, b: &[u8]) -> Result<String> {
    let key = sha(b);
    if b.is_empty() {
        return Ok(key);
    }
    let dest = root.join("objects").join(&key);
    match File::create_new(&dest) {
        Ok(mut f) => {
            f.write_all(b)?;
            f.sync_all()?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    if file_info(&dest)?["sha256"] != key {
        return Err("Object read-back mismatch".into());
    }
    Ok(key)
}

// A missing object must not disappear from both the manifest and its verification.
fn expected_files(root: &Path) -> Result<BTreeSet<String>> {
    let mut names: BTreeSet<String> = [
        "records.jsonl",
        "streams.jsonl",
        "slack.jsonl",
        "slack.bin",
        "hits.jsonl",
        "ranges.tsv",
        "index.jsonl",
        "exclusions.jsonl",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let mut require = |v: &Value| -> Result<()> {
        let key = v["sha256"]
            .as_str()
            .ok_or("Missing expected object digest")?;
        names.insert(format!("objects/{key}"));
        Ok(())
    };
    for name in ["streams.jsonl", "hits.jsonl"] {
        let path = root.join(name);
        if !path.symlink_metadata()?.is_file() {
            return Err("Not a regular ledger".into());
        }
        for line in BufReader::new(File::open(path)?).lines() {
            let v: Value = serde_json::from_str(&line?)?;
            if name == "hits.jsonl" {
                if v["kind"] == "png" {
                    require(&v)?;
                }
            } else if v["status"] == "partial" {
                for piece in v["pieces"].as_array().ok_or("Missing logical spans")? {
                    if piece["kind"] != "reallocated" {
                        require(piece)?;
                    }
                }
            } else if v["size"] != 0
                && !v["sha256"].is_null()
                && !(v["live"] == true && v["kind"] == "system")
            {
                require(&v)?;
            }
        }
    }
    Ok(names)
}

fn inventory(root: &Path, sync: bool) -> Result<Value> {
    let mut items = BTreeMap::new();
    for dir in ["", "objects"] {
        let parent = root.join(dir);
        if !parent.symlink_metadata()?.is_dir() {
            return Err("Invalid recovery directory".into());
        }
        for entry in fs::read_dir(&parent)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "Invalid output name")?;
            if dir.is_empty() && (name == "objects" || name == "manifest.json") {
                continue;
            }
            let path = entry.path();
            let info = file_info(&path)?;
            if sync {
                // Windows FlushFileBuffers needs write access. Only reopen files
                // in the private staging directory, never the original evidence.
                File::options().write(true).open(&path)?.sync_all()?;
            }
            let relative = if dir.is_empty() {
                name
            } else {
                if info["sha256"] != name {
                    return Err("Changed recovery object".into());
                }
                format!("objects/{name}")
            };
            items.insert(relative, info);
        }
    }
    if items.keys().ne(expected_files(root)?.iter()) {
        return Err("Unexpected or missing recovery files".into());
    }
    Ok(serde_json::to_value(items)?)
}

pub(super) fn verify(root: &Path, anchor: &str) -> Result<()> {
    let path = root.join("manifest.json");
    if !root.symlink_metadata()?.is_dir() || !path.symlink_metadata()?.is_file() {
        return Err("Invalid analysis directory or manifest".into());
    }
    let bytes = fs::read(path)?;
    if anchor != sha(&bytes) {
        return Err("Manifest digest mismatch".into());
    }
    let manifest: Value = serde_json::from_slice(&bytes)?;
    if manifest["schema"] != "core.ntfs-recovery.v1"
        || manifest["status"] != "analysis_complete"
        || manifest["files"] != inventory(root, false)?
    {
        return Err("Incomplete or changed analysis".into());
    }
    Ok(())
}

pub(super) fn publish(
    staged: tempfile::TempDir,
    dest: &Path,
    mut manifest: Value,
) -> Result<String> {
    let root = staged.path();
    manifest["files"] = inventory(root, true)?;
    manifest.sort_all_objects();
    let data = serde_json::to_vec_pretty(&manifest)?;
    let mut file = File::create_new(root.join("manifest.json"))?;
    file.write_all(&data)?;
    file.sync_all()?;
    drop(file);
    let anchor = sha(&data);
    verify(root, &anchor)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(dest)?;
    }
    #[cfg(not(unix))]
    fs::create_dir(dest)?;
    for entry in fs::read_dir(root)? {
        let e = entry?;
        if e.file_name() != "manifest.json" {
            fs::rename(e.path(), dest.join(e.file_name()))?;
        }
    }
    if inventory(dest, false)? != manifest["files"] {
        return Err("Publication mismatch".into());
    }
    #[cfg(unix)]
    {
        File::open(dest.join("objects"))?.sync_all()?;
        File::open(dest)?.sync_all()?;
        File::open(dest.parent().ok_or("Missing parent")?)?.sync_all()?;
    }
    fs::rename(root.join("manifest.json"), dest.join("manifest.json"))?;
    #[cfg(unix)]
    File::open(dest)?.sync_all()?;
    verify(dest, &anchor)?;
    Ok(anchor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_a_verified_report_without_overwriting_an_existing_one() -> Result<()> {
        let parent = tempfile::tempdir()?;
        let dest = parent.path().join("Recovery output");
        let stage = || -> Result<tempfile::TempDir> {
            let temp = tempfile::tempdir_in(parent.path())?;
            let root = temp.path();
            fs::create_dir(root.join("objects"))?;
            for name in [
                "records.jsonl",
                "streams.jsonl",
                "slack.jsonl",
                "slack.bin",
                "hits.jsonl",
                "ranges.tsv",
                "index.jsonl",
                "exclusions.jsonl",
            ] {
                File::create_new(root.join(name))?;
            }
            let digest = object(root, b"candidate")?;
            let mut streams = File::options()
                .write(true)
                .open(root.join("streams.jsonl"))?;
            row(
                &mut streams,
                json!({"size":9,"status":"resident","sha256":digest}),
            )?;
            Ok(temp)
        };
        let manifest = json!({"schema":"core.ntfs-recovery.v1","status":"analysis_complete"});
        let anchor = publish(stage()?, &dest, manifest.clone())?;
        verify(&dest, &anchor)?;
        assert!(publish(stage()?, &dest, manifest).is_err());
        verify(&dest, &anchor)?;
        assert!(verify(&dest, "wrong anchor").is_err());
        fs::write(dest.join("objects").join(sha(b"candidate")), b"changed")?;
        assert!(verify(&dest, &anchor).is_err());
        Ok(())
    }
}
