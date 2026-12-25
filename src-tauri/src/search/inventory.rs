//! Reuse a completed search index only for the same image parts and mode.
//! This metadata is an indexing optimization, never a verification result.
use super::SearchIndex;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

fn segment_inventory(parts: &[PathBuf], content: bool) -> Option<String> {
    let mut entries = Vec::new();
    for part in parts {
        let meta = std::fs::metadata(part).ok()?;
        if !meta.is_file() {
            return None;
        }
        let modified = meta
            .modified()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos();
        #[cfg(unix)]
        let identity = {
            use std::os::unix::fs::MetadataExt;
            (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec())
        };
        #[cfg(not(unix))]
        let identity = meta
            .created()
            .ok()?
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos();
        entries.push((part.to_str()?, meta.len(), modified, identity));
    }
    if entries.is_empty() {
        return None;
    }
    // Earlier AD1 indexes collapsed distinct records with the same path.
    let version = if parts.iter().any(|path| {
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ad1"))
    }) {
        "core-image-index-v3"
    } else {
        "core-image-index-v2"
    };
    serde_json::to_string(&(version, content, entries)).ok()
}

pub(crate) fn inventory(paths: &[String], content: bool) -> Option<String> {
    let mut parts = Vec::new();
    for path in paths {
        let segments = match Path::new(path)
            .extension()?
            .to_str()?
            .to_ascii_lowercase()
            .as_str()
        {
            "e01" => crate::ewf::get_segment_paths(path).ok()?,
            "ad1" => {
                let status = crate::ad1::get_container_status_v2(path).ok()?;
                if !status.is_complete {
                    return None;
                }
                let segments = crate::ad1::get_segment_paths(path).ok()?;
                if segments.len() != status.expected_segments as usize {
                    return None;
                }
                segments
            }
            _ => return None,
        };
        if segments.first()?.as_path() != Path::new(path) {
            return None;
        }
        parts.extend(segments);
    }
    segment_inventory(&parts, content)
}

// Discovery order can change between sessions. Compare the exact recorded
// metadata for every path without depending on the order of the containers.
fn same_inventory(saved: &str, current: &str) -> bool {
    if saved == current {
        return true;
    }
    let normalize = |value: &str| {
        let (version, content, mut entries): (String, bool, Vec<serde_json::Value>) =
            serde_json::from_str(value).ok()?;
        entries.sort_by(|left, right| left[0].as_str().cmp(&right[0].as_str()));
        Some((version, content, entries))
    };
    normalize(saved)
        .zip(normalize(current))
        .is_some_and(|(a, b)| a == b)
}

impl SearchIndex {
    pub(crate) fn matches_inventory(&self, stamp: &str) -> bool {
        self.index.load_metas().is_ok_and(|meta| {
            meta.payload
                .as_deref()
                .is_some_and(|saved| same_inventory(saved, stamp))
        })
    }

    // A normal write replaces the payload. Never mark partial or interrupted
    // builds as reusable, or trust the initial inventory after a long scan.
    pub(crate) fn finish_inventory(
        &self,
        before: Option<String>,
        paths: &[String],
        content: bool,
    ) -> Result<(), String> {
        let Some(stamp) = before else {
            return Ok(());
        };
        if inventory(paths, content).as_ref() != Some(&stamp) {
            return Err(
                "Evidence changed during indexing. Rescan the evidence and rebuild the index."
                    .into(),
            );
        }
        self.commit_with_inventory(Some(&stamp))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revision_binds_every_part_and_extraction_mode_to_one_commit() {
        let dir = tempfile::tempdir().unwrap();
        let parts = [dir.path().join("source.E01"), dir.path().join("source.E02")];
        for part in &parts {
            std::fs::write(part, b"original").unwrap();
        }
        let stamp = segment_inventory(&parts, false).unwrap();
        assert_ne!(segment_inventory(&parts, true).unwrap(), stamp);
        let ix = dir.path().join("index");
        {
            let idx = SearchIndex::open_or_create(&ix).unwrap();
            idx.commit_with_inventory(Some(&stamp)).unwrap();
        }
        let idx = SearchIndex::open_or_create(&ix).unwrap();
        assert!(idx.matches_inventory(&stamp));
        let reversed = [parts[1].clone(), parts[0].clone()];
        assert!(idx.matches_inventory(&segment_inventory(&reversed, false).unwrap()));
        assert!(!idx.matches_inventory(&segment_inventory(&reversed, true).unwrap()));
        std::fs::rename(&parts[1], dir.path().join("held")).unwrap();
        assert!(segment_inventory(&parts, false).is_none());
        std::fs::write(&parts[1], b"replaced").unwrap();
        assert!(!idx.matches_inventory(&segment_inventory(&parts, false).unwrap()));
        idx.commit().unwrap();
        assert!(!idx.matches_inventory(&stamp));
    }
}
