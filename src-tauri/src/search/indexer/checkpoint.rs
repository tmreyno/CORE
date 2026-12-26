//! Work in progress is separate from the published index. Replaying the
//! directory walk validates each entry again, but avoids repeating expensive
//! extraction. Never load source paths from this database.
use super::{CrawledEntry, IndexedText, IndexingState, SearchIndex};
use crate::search::{coverage::STATES, inventory::same_inventory};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::{path::Path, sync::atomic::Ordering, time::Instant};

const NAME: &str = "extraction-v1.sqlite3";

pub struct Checkpoint {
    db: Connection,
    resume: bool,
    pending: usize,
    flushed: Instant,
}

fn checkpoint_path(root: &Path) -> std::path::PathBuf {
    // Resolve path aliases on macOS without following a symlink at the database itself.
    root.canonicalize()
        .unwrap_or_else(|_| root.to_owned())
        .join(NAME)
}

pub(crate) fn saved(index: &SearchIndex) -> u64 {
    let path = checkpoint_path(&index.index_path);
    if !path.is_file() {
        return 0;
    }
    let read = || -> rusqlite::Result<u64> {
        let db = Connection::open_with_flags(
            path,
            // Recovery of a hot journal after an abrupt exit requires write access.
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(std::time::Duration::from_millis(100))?;
        db.execute_batch("PRAGMA trusted_schema=OFF;")?;
        db.query_row("SELECT count(*) FROM completed", [], |r| r.get(0))
    };
    read().unwrap_or(0)
}

impl Checkpoint {
    fn open(path: &Path, stamp: &str) -> rusqlite::Result<Self> {
        let db = Connection::open_with_flags(
            path,
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=NORMAL;
          CREATE TABLE IF NOT EXISTS source(id INTEGER PRIMARY KEY, stamp TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS completed(doc TEXT PRIMARY KEY, size INTEGER NOT NULL, modified INTEGER NOT NULL, coverage TEXT NOT NULL, body TEXT NOT NULL, artifact TEXT NOT NULL) WITHOUT ROWID;
          BEGIN IMMEDIATE;")?;
        let previous = db
            .query_row("SELECT stamp FROM source WHERE id=1", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()?;
        let resume = previous.is_some_and(|old| same_inventory(&old, stamp));
        if !resume {
            db.execute("DELETE FROM completed", [])?;
            db.execute("INSERT OR REPLACE INTO source VALUES(1,?1)", [stamp])?;
        }
        db.execute_batch("COMMIT; BEGIN IMMEDIATE;")?;
        Ok(Self {
            db,
            resume,
            pending: 0,
            flushed: Instant::now(),
        })
    }

    fn lookup(&self, entry: &CrawledEntry) -> Option<IndexedText> {
        if !self.resume {
            return None;
        }
        let mut statement = self.db.prepare_cached("SELECT coverage,body,artifact FROM completed
          WHERE doc=?1 AND size=?2 AND modified=?3 AND length(CAST(body AS BLOB))<=?4 AND length(CAST(artifact AS BLOB))<=262144").ok()?;
        let (status, content, artifact) = statement
            .query_row(
                params![
                    entry.doc_id,
                    entry.size,
                    entry.modified,
                    super::MAX_STREAM_TEXT_BYTES
                ],
                |row| Ok((row.get::<_, String>(0)?, row.get(1)?, row.get(2)?)),
            )
            .ok()?;
        let coverage = *STATES.iter().find(|s| **s == status)?;
        if !reusable(coverage) {
            return None;
        }
        Some(IndexedText {
            content,
            artifact,
            coverage,
        })
    }

    fn save(&mut self, entry: &CrawledEntry, text: &IndexedText) -> rusqlite::Result<()> {
        self.db
            .prepare_cached("INSERT OR REPLACE INTO completed VALUES(?1,?2,?3,?4,?5,?6)")?
            .execute(params![
                entry.doc_id,
                entry.size,
                entry.modified,
                text.coverage,
                text.content,
                text.artifact
            ])?;
        self.pending += 1;
        if self.pending >= 128 || self.flushed.elapsed().as_secs() >= 2 {
            self.flush()?;
        }
        Ok(())
    }
    fn flush(&mut self) -> rusqlite::Result<()> {
        self.db.execute_batch("COMMIT; BEGIN IMMEDIATE;")?;
        self.flushed = Instant::now();
        self.pending = 0;
        Ok(())
    }
}

fn reusable(status: &str) -> bool {
    !matches!(
        status,
        "unreadable"
            | "failed"
            | "ocr_failed"
            | "ocr_unavailable"
            | "directory"
            | "metadata_only"
            | "unknown"
    )
}

impl IndexingState {
    pub(super) fn checkpoint_extract(
        &self,
        entry: &CrawledEntry,
        extract: impl FnOnce() -> IndexedText,
    ) -> IndexedText {
        if entry.is_dir || entry.empty_stream {
            return extract();
        }
        if let Some(item) = self
            .checkpoint
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref()?.lookup(entry))
        {
            self.resumed.fetch_add(1, Ordering::Relaxed);
            if !item.content.is_empty() {
                self.content_extracted.fetch_add(1, Ordering::Relaxed);
            }
            return item;
        }
        // Keep I/O, recognition and decoding outside the shared lock.
        let item = extract();
        if reusable(item.coverage) {
            if let Ok(mut slot) = self.checkpoint.lock() {
                if let Some(cp) = slot.as_mut() {
                    if let Err(err) = cp.save(entry, &item) {
                        tracing::warn!("Cannot store extraction checkpoint: {err}");
                        *slot = None;
                        self.checkpoint_error.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
        item
    }
    pub(super) fn flush_checkpoint(&self) {
        if let Ok(mut slot) = self.checkpoint.lock() {
            if let Some(cp) = slot.as_mut() {
                if let Err(err) = cp.flush() {
                    tracing::warn!("Cannot flush extraction checkpoint: {err}");
                    self.checkpoint_error.store(true, Ordering::Relaxed);
                }
            }
        }
    }
}

// Drop also flushes on cancellation, read error or window close. A completed
// publication no longer needs the temporary copy of evidence text.
pub(super) struct Session<'a> {
    state: &'a IndexingState,
    path: std::path::PathBuf,
}
impl<'a> Session<'a> {
    pub(super) fn start(
        index: &SearchIndex,
        state: &'a IndexingState,
        stamp: Option<&str>,
    ) -> Self {
        let path = checkpoint_path(&index.index_path);
        if let Some(stamp) = stamp {
            match Checkpoint::open(&path, stamp) {
                Ok(cp) => *state.checkpoint.lock().unwrap_or_else(|e| e.into_inner()) = Some(cp),
                Err(err) => {
                    tracing::warn!("Checkpoint unavailable: {err}");
                    state.checkpoint_error.store(true, Ordering::Relaxed);
                }
            }
        }
        Self { state, path }
    }
    pub(super) fn published(&self) {
        let active = self
            .state
            .checkpoint
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        // A completed rebuild of an empty project or non-image evidence can
        // supersede an interrupted image index even without its own stamp.
        let cleanup = || -> rusqlite::Result<()> {
            let db = if let Some(cp) = active {
                cp.db
            } else {
                if !self.path.is_file() {
                    return Ok(());
                }
                let db = Connection::open_with_flags(
                    &self.path,
                    OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
                )?;
                db.execute_batch("PRAGMA trusted_schema=OFF; BEGIN IMMEDIATE;")?;
                db
            };
            db.execute_batch("DELETE FROM completed; DELETE FROM source; COMMIT; VACUUM;")
        };
        if let Err(err) = cleanup() {
            self.state.checkpoint_error.store(true, Ordering::Relaxed);
            tracing::warn!("Checkpoint cleanup: {err}");
        }
    }
}
impl Drop for Session<'_> {
    fn drop(&mut self) {
        let mut guard = self
            .state
            .checkpoint
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(cp) = guard.take() {
            if let Err(err) = cp.db.execute_batch("COMMIT;") {
                tracing::warn!("Checkpoint commit: {err}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn checkpoint_accepts_an_aliased_index_but_never_a_linked_database() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let index = root.path().join("index");
        let alias = root.path().join("alias");
        std::fs::create_dir(&index).unwrap();
        symlink(&index, &alias).unwrap();
        let checkpoint = Checkpoint::open(&checkpoint_path(&alias), "stamp").unwrap();
        drop(checkpoint);
        assert!(
            Checkpoint::open(&checkpoint_path(&index), "stamp")
                .unwrap()
                .resume
        );

        let target = root.path().join("other.sqlite3");
        std::fs::rename(index.join(NAME), &target).unwrap();
        symlink(&target, index.join(NAME)).unwrap();
        assert!(Checkpoint::open(&checkpoint_path(&alias), "stamp").is_err());
    }

    #[test]
    fn resume_validates_entry_and_segments_and_retries_read_failures() {
        let tmp = tempfile::tempdir().unwrap();
        let index = SearchIndex::open_or_create(tmp.path()).unwrap();
        let state = IndexingState::new();
        let mut entry = CrawledEntry {
            doc_id: "source:a".into(),
            container_path: "source.E01".into(),
            container_type: "e01".into(),
            entry_path: "a.txt".into(),
            filename: "a.txt".into(),
            extension: "txt".into(),
            size: 12,
            modified: 13,
            is_dir: false,
            category: "text".into(),
            empty_stream: false,
            text_eligible: true,
            data_addr: None,
        };
        let text = || IndexedText {
            content: "saved".repeat(80_000),
            artifact: "".into(),
            coverage: "extracted",
        };
        let inventory = r#"["v1",true,[["source.E01",12,1],["source.E02",8,2]]]"#;
        let reordered = r#"["v1",true,[["source.E02",8,2],["source.E01",12,1]]]"#;
        {
            let _interrupted = Session::start(&index, &state, Some(inventory));
            state.checkpoint_extract(&entry, text);
            let mut bad = entry.clone();
            bad.doc_id = "bad".into();
            state.checkpoint_extract(&bad, || IndexedText {
                coverage: "unreadable",
                ..text()
            });
        }
        assert_eq!(saved(&index), 1);
        {
            let _resume = Session::start(&index, &state, Some(reordered));
            let recovered = state.checkpoint_extract(&entry, || panic!("unnecessary extraction"));
            // Streaming output can exceed the original 256 KiB checkpoint limit.
            assert_eq!(recovered.content, "saved".repeat(80_000));
            entry.size += 1;
            assert!(state
                .checkpoint
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .lookup(&entry)
                .is_none());
            entry.size -= 1;
            entry.modified += 1;
            assert!(state
                .checkpoint
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .lookup(&entry)
                .is_none());
            entry.modified -= 1;
        }
        let changed = inventory.replace("8,2", "8,3");
        let resumed = Session::start(&index, &state, Some(&changed));
        let updated = state.checkpoint_extract(&entry, || IndexedText {
            content: "new".into(),
            ..text()
        });
        assert_eq!(updated.content, "new");
        drop(resumed);
        assert_eq!(saved(&index), 1);
        Session::start(&index, &state, None).published();
        assert_eq!(saved(&index), 0);
    }
}
