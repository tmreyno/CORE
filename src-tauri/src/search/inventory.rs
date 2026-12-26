//! Reuse a completed search index only for the same image parts and mode.
//! This metadata is an indexing optimization, never a verification result.
use super::SearchIndex;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

// Native recognition changes which sources can produce text, even for the
// same app revision. A copied index must not masquerade as a local OCR pass.
pub(super) const INVENTORY_VERSION: &str = if cfg!(all(target_os = "macos", core_macos_ocr)) {
    "core-image-index-v8-vision"
} else {
    "core-image-index-v8"
};

fn header(payload: Option<&str>) -> Option<(&str, bool)> {
    let (version, content, entries): (&str, bool, Vec<serde::de::IgnoredAny>) =
        serde_json::from_str(payload?).ok()?;
    (!entries.is_empty()).then_some((version, content))
}

pub(super) fn recorded_content(payload: Option<&str>) -> Option<bool> {
    let (version, content) = header(payload)?;
    (version == INVENTORY_VERSION).then_some(content)
}

// Older inventories cannot certify current extraction, but do preserve the
// user's request to index text even when no file produced searchable content.
pub(super) fn saved_mode(payload: Option<&str>) -> Option<bool> {
    let (version, content) = header(payload)?;
    matches!(
        version,
        "core-image-index-v8-vision"
            | "core-image-index-v8"
            | "core-image-index-v7-vision"
            | "core-image-index-v7"
            | "core-image-index-v6"
            | "core-image-index-v2"
            | "core-image-index-v3"
            | "core-image-index-v4"
            | "core-image-index-v5"
    )
    .then_some(content)
}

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
    serde_json::to_string(&(INVENTORY_VERSION, content, entries)).ok()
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
                let mut segments = crate::ad1::get_segment_paths(path).ok()?;
                if segments.len() != status.expected_segments as usize {
                    return None;
                }
                // AD1 v2 opens the supplied primary path verbatim. Only the
                // subsequent segment names use the generated lowercase suffix.
                *segments.first_mut()? = PathBuf::from(path);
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
pub(super) fn same_inventory(saved: &str, current: &str) -> bool {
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

    /// Older inventories may stage a replacement when every part is still
    /// identical. They cannot be reused as a completed current extraction.
    pub(super) fn can_stage_previous(&self, stamp: &str) -> bool {
        self.index.load_metas().is_ok_and(|meta| {
            let Some(saved) = meta.payload.as_deref() else {
                return false;
            };
            let Some((version, _)) = header(Some(saved)) else {
                return false;
            };
            saved_mode(Some(saved)).is_some()
                && same_inventory(saved, &stamp.replacen(INVENTORY_VERSION, version, 1))
        })
    }

    // Validate even when salvaging a partial traversal. Only a complete
    // traversal may receive a reusable stamp. The caller rolls back on error.
    pub(crate) fn finish_inventory(
        &self,
        before: Option<&str>,
        paths: &[String],
        content: bool,
        complete: bool,
        state: &super::indexer::IndexingState,
    ) -> Result<(), String> {
        if state.is_cancelled() {
            return Err("Indexing cancelled".into());
        }
        self.commit_checked(before.filter(|_| complete), || {
            if before.is_some() && inventory(paths, content).as_deref() != before {
                return Err(
                    "Evidence changed during indexing. Rescan the evidence and rebuild the index."
                        .into(),
                );
            }
            // Do not wait on pause with the writer locked.
            if state.cancel.load(std::sync::atomic::Ordering::Acquire) {
                return Err("Indexing cancelled".into());
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uppercase_ad1_primary_tracks_every_available_part() {
        let dir = tempfile::tempdir().unwrap();
        let primary = dir.path().join("case.AD1");
        let second = dir.path().join("case.ad2");
        let mut header = vec![0u8; 65_536];
        header[..16].copy_from_slice(b"ADSEGMENTEDFILE\0");
        header[0x18] = 1; // segment index
        header[0x1c] = 2; // total segments
        header[0x22] = 1; // one 64 KiB fragment
        header[0x200..0x210].copy_from_slice(b"ADLOGICALIMAGE\0\0");
        std::fs::write(&primary, &header).unwrap();
        let paths = [primary.to_str().unwrap().to_owned()];
        assert!(inventory(&paths, true).is_none());
        header[0x18] = 2;
        std::fs::write(&second, &header).unwrap();
        let stamp = inventory(&paths, true).unwrap();
        assert_eq!(Some(stamp), segment_inventory(&[primary, second], true));
    }

    #[test]
    fn schema_migration_carries_only_the_old_content_preference() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("source.E01");
        std::fs::write(&part, b"original").unwrap();
        let old = segment_inventory(&[part], true)
            .unwrap()
            .replace(INVENTORY_VERSION, "core-image-index-v2");
        let ix = dir.path().join("index");
        std::fs::create_dir(&ix).unwrap();
        {
            let mut schema = tantivy::schema::Schema::builder();
            schema.add_text_field("content", tantivy::schema::TEXT | tantivy::schema::STORED);
            let index = tantivy::Index::create_in_dir(&ix, schema.build()).unwrap();
            let mut writer = index
                .writer::<tantivy::TantivyDocument>(50_000_000)
                .unwrap();
            let mut commit = writer.prepare_commit().unwrap();
            commit.set_payload(&old);
            commit.commit().unwrap();
        }
        let idx = SearchIndex::open_or_create(&ix).unwrap();
        let stats = idx.stats().unwrap();
        assert_eq!(stats.content_requested, Some(true));
        assert_eq!(stats.coverage["inventoryRecorded"], false);
        assert!(!idx.matches_inventory(&old));
    }

    #[test]
    fn old_extraction_revisions_rebuild_and_preserve_mode_with_zero_text_hits() {
        let dir = tempfile::tempdir().unwrap();
        for (ext, old_version) in [
            ("E01", "core-image-index-v2"),
            ("ad1", "core-image-index-v3"),
            ("e01", "core-image-index-v4"),
            ("AD1", "core-image-index-v5"),
            ("E01", "core-image-index-v6"),
            ("E01", "core-image-index-v7-vision"),
        ] {
            let part = dir.path().join(format!("source.{ext}"));
            std::fs::write(&part, b"original").unwrap();
            let stamp = segment_inventory(&[part], true).unwrap();
            let old = stamp.replace(INVENTORY_VERSION, old_version);
            assert!(!same_inventory(&old, &stamp));
            assert_eq!(recorded_content(Some(&old)), None);
            assert_eq!(recorded_content(Some(&stamp)), Some(true));
            let ix = dir.path().join(ext);
            {
                let idx = SearchIndex::open_or_create(&ix).unwrap();
                idx.commit_with_inventory(Some(&old)).unwrap();
            }
            let idx = SearchIndex::open_or_create(&ix).unwrap();
            let stats = idx.stats().unwrap();
            assert_eq!(stats.content_indexed_docs, 0);
            assert_eq!(stats.content_requested, Some(true));
            assert!(!idx.matches_inventory(&stamp));
            idx.commit_with_inventory(Some(&stamp)).unwrap();
            assert!(idx.matches_inventory(&stamp));
            idx.commit().unwrap();
            assert_eq!(idx.stats().unwrap().content_requested, None);
        }
    }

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
