//! Re-extract only newly supported files from a completed v6/v7 E01 inventory.
//! All writes remain invisible until the segment inventory is checked again.
use super::*;
use crate::search::{inventory, SearchFields};
use rayon::prelude::*;
use tantivy::{schema::Value, TantivyDocument};

const PREVIOUS: &str = if cfg!(all(target_os = "macos", core_macos_ocr)) {
    "core-image-index-v7-vision"
} else {
    "core-image-index-v7"
};
const LEGACY: &str = "core-image-index-v6";
const INVALID: &str = "Inconsistent search records. Rebuild the search index.";
const CANCELLED: &str = "Indexing cancelled";

pub fn update_or_rebuild(
    index: &SearchIndex,
    paths: &[String],
    content: bool,
    state: &IndexingState,
) -> Result<u64, String> {
    let eligible = content
        && !paths.is_empty()
        && paths.iter().all(|p| {
            Path::new(p)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("e01"))
        });
    let stamp = eligible
        .then(|| inventory::inventory(paths, true))
        .flatten()
        .filter(|current| {
            [PREVIOUS, LEGACY].iter().any(|v| {
                index.matches_inventory(&current.replacen(inventory::INVENTORY_VERSION, v, 1))
            })
        });
    let Some(stamp) = stamp else {
        return rebuild_index(index, paths, content, state);
    };
    for path in paths {
        if state.is_cancelled() {
            return Err(CANCELLED.into());
        }
        crate::containers::invalidate_byte_sources_under(Path::new(path));
        // Catch image-level failures before replacing any prior content.
        crate::containers::open_cached_ewf_vfs(path, "/", "e01").map_err(|e| e.to_string())?;
    }
    upgrade(index, paths, stamp, state, |entry| {
        index_text(&entry.container_path, entry, true, state)
    })
}

// Never use a stored path as a host filename, or trust the index to choose
// the container reader. Both must match the current project's E01 inputs.
fn candidate(
    doc: &TantivyDocument,
    fields: &SearchFields,
    paths: &[String],
    legacy: bool,
) -> Result<Option<CrawledEntry>, &'static str> {
    let read = |f| doc.get_first(f).and_then(|v| v.as_str()).ok_or(INVALID);
    let path = read(fields.container_path)?;
    let inner = read(fields.entry_path)?;
    let name = read(fields.filename)?;
    let ext = read(fields.extension)?;
    let id = read(fields.doc_id)?;
    let coverage = read(fields.coverage)?;
    let is_dir = doc
        .get_first(fields.is_dir)
        .and_then(|v| v.as_u64())
        .ok_or(INVALID)?;
    if read(fields.container_type)? != "e01"
        || !paths.iter().any(|p| p == path)
        || id.strip_prefix(path).and_then(|s| s.strip_prefix(':')) != Some(inner)
        || !inner.starts_with('/')
        || inner.contains(['\0', '\\'])
        || inner[1..].split('/').any(|s| matches!(s, "" | "." | ".."))
        || inner.rsplit('/').next() != Some(name)
        || is_dir > 1
    {
        return Err(INVALID);
    }
    let size = doc
        .get_first(fields.size)
        .and_then(|v| v.as_u64())
        .ok_or(INVALID)?;
    // Existing Vision results and unrelated shortcuts have not changed.
    let changed = if legacy {
        expanded_format(name, ext)
    } else {
        (super::super::forensic::streamable(ext) && super::super::forensic::supports(name, ext))
            || super::super::documents::streamable(ext, size)
            || matches!(ext, "pst" | "ost" | "msg" | "eml" | "mbox")
            || (coverage == "unsupported" && super::super::extract::legacy_format(ext))
    };
    if is_dir == 1
        || matches!(coverage, "directory" | "empty")
        || (coverage != "unreadable" && !changed)
    {
        return Ok(None);
    }
    if Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
        != ext
    {
        return Err(INVALID);
    }
    let category = classify_extension(ext);
    Ok(Some(CrawledEntry {
        doc_id: id.into(),
        container_path: path.into(),
        container_type: "e01".into(),
        entry_path: inner.into(),
        filename: name.into(),
        extension: ext.into(),
        size,
        modified: doc
            .get_first(fields.modified)
            .and_then(|v| v.as_i64())
            .ok_or(INVALID)?,
        is_dir: false,
        category: category.into(),
        text_eligible: is_text_eligible(category),
        empty_stream: false,
        data_addr: None,
    }))
}

fn upgrade(
    index: &SearchIndex,
    paths: &[String],
    stamp: String,
    state: &IndexingState,
    extract: impl Fn(&CrawledEntry) -> IndexedText + Sync,
) -> Result<u64, String> {
    let legacy = index.matches_inventory(&stamp.replacen(inventory::INVENTORY_VERSION, LEGACY, 1));
    let session = checkpoint::Session::start(index, state, Some(&stamp));
    let searcher = index.searcher();
    let total = searcher.num_docs();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(std::thread::available_parallelism().map_or(2, |n| n.get().min(4)))
        .stack_size(8 * 1024 * 1024)
        .build()
        .map_err(|e| e.to_string())?;
    let flush = |batch: &mut Vec<CrawledEntry>| -> Result<(), String> {
        let decoded: Vec<_> = pool.install(|| {
            batch
                .par_iter()
                .map(|entry| (!state.is_cancelled()).then(|| extract(entry)))
                .collect()
        });
        for (entry, text) in batch.drain(..).zip(decoded) {
            let text = text.ok_or(CANCELLED)?;
            if state.is_cancelled() {
                return Err(CANCELLED.into());
            }
            index.add_with_coverage(
                &entry.doc_id,
                &entry.container_path,
                "e01",
                &entry.entry_path,
                &entry.filename,
                &entry.extension,
                &text.content,
                entry.size,
                entry.modified,
                false,
                &entry.category,
                text.coverage,
                &text.artifact,
            )?;
            state.files_indexed.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    };
    let progress = |phase, name: &str| {
        if let Some(emit) = &state.emit {
            emit(state.progress(
                if paths.len() == 1 {
                    &paths[0]
                } else {
                    "Evidence"
                },
                phase,
                name,
            ));
        }
    };
    let errors_before = state.content_errors.load(Ordering::Relaxed);
    let stage = || -> Result<(), String> {
        state.files_total.store(total, Ordering::Relaxed);
        progress(IndexPhase::Scanning, "Checking existing index");
        let mut last = std::time::Instant::now();
        let mut batch = Vec::with_capacity(32);
        for segment in searcher.segment_readers() {
            let store = segment.get_store_reader(1).map_err(|e| e.to_string())?;
            for id in segment.doc_ids_alive() {
                if state.is_cancelled() {
                    return Err(CANCELLED.into());
                }
                let doc = store
                    .get::<TantivyDocument>(id)
                    .map_err(|e| e.to_string())?;
                if let Some(entry) = candidate(&doc, &index.fields, paths, legacy)? {
                    batch.push(entry);
                    if batch.len() == 32 {
                        flush(&mut batch)?;
                    }
                } else {
                    state.files_indexed.fetch_add(1, Ordering::Relaxed);
                    if doc
                        .get_first(index.fields.content)
                        .and_then(|v| v.as_str())
                        .is_some_and(|s| !s.is_empty())
                    {
                        state.content_extracted.fetch_add(1, Ordering::Relaxed);
                    }
                }
                if last.elapsed().as_millis() >= 400 {
                    let name = doc
                        .get_first(index.fields.filename)
                        .and_then(|v| v.as_str())
                        .unwrap_or_default();
                    progress(IndexPhase::ExtractingContent, name);
                    last = std::time::Instant::now();
                }
            }
        }
        flush(&mut batch)?;
        if state.is_cancelled() {
            return Err(CANCELLED.into());
        }
        progress(IndexPhase::Committing, "");
        index.finish_inventory(Some(&stamp), paths, true, true, state)
    };
    if let Err(error) = stage() {
        rollback_staged(index).map_err(|reason| format!("{error}. {reason}"))?;
        return Err(error);
    }
    session.published();
    // A file-level read error is durable coverage, just as in a full rebuild.
    let errors = state.content_errors.load(Ordering::Relaxed) - errors_before;
    if errors > 0 {
        return Err(format!(
            "Partial index. {}",
            state.take_read_warning(errors)
        ));
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insert(index: &SearchIndex, path: &str, kind: &str, name: &str, coverage: &str) {
        let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
        index
            .add_with_coverage(
                &format!("{path}:/{name}"),
                path,
                kind,
                &format!("/{name}"),
                name,
                ext,
                if coverage == "extracted" {
                    "preserved"
                } else {
                    ""
                },
                88,
                100,
                coverage == "directory",
                classify_extension(ext),
                coverage,
                "original metadata",
            )
            .unwrap();
    }

    fn fixture() -> (tempfile::TempDir, SearchIndex, Vec<String>, String) {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("test.E01");
        std::fs::write(&image, b"image").unwrap();
        let paths = vec![image.to_str().unwrap().to_owned()];
        let stamp = inventory::inventory(&paths, true).unwrap();
        let index = SearchIndex::open_or_create(&dir.path().join("index")).unwrap();
        for (name, coverage) in [
            ("kept.txt", "extracted"),
            ("file.doc", "unsupported"),
            ("retry.txt", "unreadable"),
            ("empty.xls", "empty"),
            ("dir.ppt", "directory"),
        ] {
            insert(&index, &paths[0], "e01", name, coverage);
        }
        index
            .commit_with_inventory(Some(&stamp.replacen(
                inventory::INVENTORY_VERSION,
                PREVIOUS,
                1,
            )))
            .unwrap();
        (dir, index, paths, stamp)
    }

    #[test]
    fn upgrades_only_live_candidates_and_preserves_the_rest() {
        let (_dir, index, paths, stamp) = fixture();
        let state = IndexingState::new();
        let total = upgrade(&index, &paths, stamp.clone(), &state, |entry| {
            assert!(matches!(entry.filename.as_str(), "file.doc" | "retry.txt"));
            assert_eq!(entry.size, 88);
            assert_eq!(entry.modified, 100);
            IndexedText {
                content: "upgraded".into(),
                artifact: "new".into(),
                coverage: "legacy",
            }
        })
        .unwrap();
        assert_eq!(total, 5);
        assert_eq!(state.files_indexed.load(Ordering::Relaxed), total);
        assert!(index.matches_inventory(&stamp));
        let stats = index.stats().unwrap();
        assert_eq!(stats.num_docs, 5);
        assert_eq!(stats.content_indexed_docs, 3);
        assert_eq!(stats.coverage["counts"]["legacy"], 2);
        assert_eq!(stats.coverage["counts"]["extracted"], 1);
    }

    #[test]
    fn changed_segments_roll_back_pending_deletions_and_additions() {
        let (_dir, index, paths, stamp) = fixture();
        let old = stamp.replacen(inventory::INVENTORY_VERSION, PREVIOUS, 1);
        let state = IndexingState::new();
        assert!(index.can_stage_previous(&stamp));
        std::fs::write(&paths[0], b"changed").unwrap();
        assert!(!index.can_stage_previous(&inventory::inventory(&paths, true).unwrap()));
        let result = upgrade(&index, &paths, stamp, &state, |_| {
            IndexedText::skipped("failed")
        });
        assert!(result.unwrap_err().contains("Evidence changed"));
        assert!(index.matches_inventory(&old));
        index.commit().unwrap(); // No leaked deletions in a future unrelated commit.
        assert_eq!(index.stats().unwrap().coverage["counts"]["failed"], 0);
    }

    #[test]
    fn cancellation_at_publication_keeps_the_catalog_and_extractions() {
        let (_dir, index, paths, stamp) = fixture();
        let old = stamp.replacen(inventory::INVENTORY_VERSION, PREVIOUS, 1);
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let mut state = IndexingState::with_progress(move |event| {
            if matches!(event.phase, IndexPhase::Committing) {
                flag.store(true, Ordering::Release);
            }
        });
        state.cancel = cancel;
        let result = upgrade(&index, &paths, stamp, &state, |entry| {
            state.checkpoint_extract(entry, || IndexedText::skipped("empty_text"))
        });
        assert_eq!(result.unwrap_err(), CANCELLED);
        assert!(index.matches_inventory(&old));
        assert_eq!(checkpoint::saved(&index), 2);
    }

    #[test]
    fn cancel_or_invalid_source_cannot_publish_an_upgrade() {
        let (_dir, index, paths, stamp) = fixture();
        let state = IndexingState::new();
        state.control("cancel").unwrap();
        let result = upgrade(&index, &paths, stamp.clone(), &state, |_| panic!());
        assert_eq!(result.unwrap_err(), CANCELLED);
        assert!(!index.matches_inventory(&stamp));

        insert(&index, &paths[0], "disk", "other.doc", "unsupported");
        index.commit().unwrap();
        let result = upgrade(&index, &paths, stamp, &IndexingState::new(), |_| panic!());
        assert_eq!(result.unwrap_err(), INVALID);
    }
}
