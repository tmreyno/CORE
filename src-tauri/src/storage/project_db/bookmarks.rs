// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Bookmark, note, and tag operations.

use super::database::ProjectDatabase;
use super::types::*;
use crate::project::{ProjectBookmark, ProjectNote, ProjectTag};
use rusqlite::{params, Result as SqlResult};
use std::collections::HashMap;

// The manifest may predate the last committed annotation operation. A missing
// DB row alone cannot distinguish a deletion from an unseeded legacy project.
// Keep one marker per ID, in the same transaction as its row and FTS update.
// Labels and note context have no columns in the legacy tables.
fn mark_change(
    conn: &rusqlite::Connection,
    generations: Option<&[String]>,
    kind: &str,
    id: &str,
    deleted: bool,
    labels: &[String],
    context: Option<&HashMap<String, serde_json::Value>>,
) -> SqlResult<()> {
    let Some(generations) = generations else {
        // A seed from the manifest is not a user edit.
        return Ok(());
    };
    let generation = match generations {
        [generation] | [generation, _] => generation,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    let owner: Option<String> = conn.query_row(
        "SELECT (SELECT value FROM schema_meta WHERE key='project_id')",
        [],
        |row| row.get(0),
    )?;
    for token in generations {
        let [project, save] = serde_json::from_str::<[String; 2]>(token)
            .map_err(|_| rusqlite::Error::InvalidQuery)?;
        if save.is_empty() || project.is_empty() || owner.as_ref().is_some_and(|id| id != &project)
        {
            return Err(rusqlite::Error::InvalidParameterName(
                "annotation project identity".into(),
            ));
        }
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS annotation_recovery (
            kind TEXT NOT NULL, id TEXT NOT NULL, generation TEXT NOT NULL, pending TEXT,
            deleted INTEGER NOT NULL CHECK(deleted IN (0,1)),
            labels TEXT NOT NULL, context TEXT, PRIMARY KEY(kind,id)
        )",
    )?;
    conn.execute(
        "INSERT INTO annotation_recovery (kind,id,generation,deleted,labels,context,pending)
         VALUES (?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(kind,id) DO UPDATE SET generation=excluded.generation, pending=excluded.pending,
            deleted=excluded.deleted, labels=excluded.labels, context=excluded.context",
        params![
            kind, id, generation, deleted, serde_json::json!(labels).to_string(),
            context.map(|c| serde_json::json!(c).to_string()), generations.get(1)
        ],
    )?;
    Ok(())
}

fn decode<T: serde::de::DeserializeOwned>(row: &rusqlite::Row<'_>, index: usize) -> SqlResult<T> {
    let text: String = row.get(index)?;
    serde_json::from_str(&text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, Box::new(e))
    })
}

impl ProjectDatabase {
    pub fn recover_annotations(&self, generation: &str) -> SqlResult<Option<DbAnnotationRecovery>> {
        let conn = self.conn.lock();
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='annotation_recovery')",
            [], |r| r.get(0),
        )?;
        if !exists {
            return Ok(None);
        }
        // Read authoritative, untruncated fields in one snapshot. A missing
        // live row or malformed context aborts the entire restore.
        let mut stmt = conn.prepare(
            "SELECT r.kind, r.id, r.deleted, r.labels, r.context,
                    b.target_type, b.target_path, b.name, b.created_by, b.created_at,
                    b.color, b.notes, b.context,
                    n.target_type, n.target_path, n.title, n.content, n.created_by,
                    n.created_at, n.modified_at, n.priority,
                    t.name, t.color, t.description, t.created_at
             FROM annotation_recovery r
             LEFT JOIN bookmarks b ON r.kind='bookmark' AND r.id=b.id
             LEFT JOIN notes n ON r.kind='note' AND r.id=n.id
             LEFT JOIN tags t ON r.kind='tag' AND r.id=t.id
             WHERE r.generation=?1 OR r.pending=?1 ORDER BY r.rowid",
        )?;
        let mut rows = stmt.query([generation])?;
        let mut changes = DbAnnotationRecovery::default();
        let mut remaining = crate::project::PROJECT_FILE_READ_MAX_BYTES;
        while let Some(row) = rows.next()? {
            // A companion database is external input. Bound the aggregate
            // text before allocating strings or decoding nested JSON.
            for index in 0..row.as_ref().column_count() {
                if let rusqlite::types::ValueRef::Text(bytes) = row.get_ref(index)? {
                    remaining = remaining.checked_sub(bytes.len() as u64).ok_or_else(|| {
                        rusqlite::Error::SqliteFailure(
                            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_TOOBIG),
                            Some("Annotation recovery exceeds the project size limit".into()),
                        )
                    })?;
                }
            }
            let kind: String = row.get(0)?;
            let id = row.get(1)?;
            let deleted: bool = row.get(2)?;
            match (kind.as_str(), deleted) {
                ("bookmark", true) => changes.deleted.bookmarks.push(id),
                ("note", true) => changes.deleted.notes.push(id),
                ("tag", true) => changes.deleted.tags.push(id),
                ("bookmark", false) => changes.bookmarks.push(ProjectBookmark {
                    id,
                    tags: decode(row, 3)?,
                    target_type: row.get(5)?,
                    target_path: row.get(6)?,
                    name: row.get(7)?,
                    created_by: row.get(8)?,
                    created_at: row.get(9)?,
                    color: row.get(10)?,
                    notes: row.get(11)?,
                    context: if matches!(row.get_ref(12)?, rusqlite::types::ValueRef::Null) {
                        None
                    } else {
                        Some(decode(row, 12)?)
                    },
                }),
                ("note", false) => changes.notes.push(ProjectNote {
                    id,
                    tags: decode(row, 3)?,
                    context: if matches!(row.get_ref(4)?, rusqlite::types::ValueRef::Null) {
                        None
                    } else {
                        Some(decode(row, 4)?)
                    },
                    target_type: row.get(13)?,
                    target_path: row.get(14)?,
                    title: row.get(15)?,
                    content: row.get(16)?,
                    created_by: row.get(17)?,
                    created_at: row.get(18)?,
                    modified_at: row.get(19)?,
                    priority: row.get(20)?,
                }),
                ("tag", false) => changes.tags.push(ProjectTag {
                    id,
                    name: row.get(21)?,
                    color: row.get(22)?,
                    description: row.get(23)?,
                    created_at: row.get(24)?,
                }),
                _ => return Err(rusqlite::Error::InvalidQuery),
            }
        }
        Ok(Some(changes))
    }

    // ========================================================================
    // Bookmark Operations
    // ========================================================================

    /// Insert or update a bookmark
    pub fn upsert_bookmark(&self, b: &DbBookmark) -> SqlResult<()> {
        self.upsert_bookmark_for_snapshot(b, None, &[])
    }

    pub fn upsert_bookmark_for_snapshot(
        &self,
        b: &DbBookmark,
        generations: Option<&[String]>,
        labels: &[String],
    ) -> SqlResult<()> {
        let mut guard = self.conn.lock();
        let conn = guard.transaction()?;
        conn.execute(
            "INSERT INTO bookmarks (id, target_type, target_path, name, created_by, created_at, color, notes, context)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                color = excluded.color,
                notes = excluded.notes,
                context = excluded.context",
            params![
                b.id, b.target_type, b.target_path, b.name,
                b.created_by, b.created_at, b.color, b.notes, b.context,
            ],
        )?;
        mark_change(&conn, generations, "bookmark", &b.id, false, labels, None)?;
        conn.commit()
    }

    /// Get all bookmarks
    pub fn get_bookmarks(&self) -> SqlResult<Vec<DbBookmark>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, target_type, target_path, name, created_by, created_at, color, notes, context
             FROM bookmarks ORDER BY created_at DESC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(DbBookmark {
                id: row.get(0)?,
                target_type: row.get(1)?,
                target_path: row.get(2)?,
                name: row.get(3)?,
                created_by: row.get(4)?,
                created_at: row.get(5)?,
                color: row.get(6)?,
                notes: row.get(7)?,
                context: row.get(8)?,
            })
        })?;

        rows.collect()
    }

    /// Delete a bookmark by ID
    pub fn delete_bookmark(&self, id: &str, generations: Option<&[String]>) -> SqlResult<()> {
        let mut guard = self.conn.lock();
        let conn = guard.transaction()?;
        conn.execute("DELETE FROM bookmarks WHERE id = ?1", params![id])?;
        conn.execute(
            "DELETE FROM tag_assignments WHERE target_type = 'bookmark' AND target_id = ?1",
            params![id],
        )?;
        mark_change(&conn, generations, "bookmark", id, true, &[], None)?;
        conn.commit()
    }

    // ========================================================================
    // Note Operations
    // ========================================================================

    /// Insert or update a note
    pub fn upsert_note(
        &self,
        n: &DbNote,
        generations: Option<&[String]>,
        labels: &[String],
        context: Option<&HashMap<String, serde_json::Value>>,
    ) -> SqlResult<()> {
        let mut guard = self.conn.lock();
        let conn = guard.transaction()?;
        conn.execute(
            "INSERT INTO notes (id, target_type, target_path, title, content, created_by, created_at, modified_at, priority)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                content = excluded.content,
                modified_at = excluded.modified_at,
                priority = excluded.priority",
            params![
                n.id, n.target_type, n.target_path, n.title, n.content,
                n.created_by, n.created_at, n.modified_at, n.priority,
            ],
        )?;
        mark_change(&conn, generations, "note", &n.id, false, labels, context)?;
        conn.commit()
    }

    /// Get all notes
    pub fn get_notes(&self) -> SqlResult<Vec<DbNote>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, target_type, target_path, title, content, created_by, created_at, modified_at, priority
             FROM notes ORDER BY modified_at DESC",
        )?;

        let rows = stmt.query_map([], |row| {
            Ok(DbNote {
                id: row.get(0)?,
                target_type: row.get(1)?,
                target_path: row.get(2)?,
                title: row.get(3)?,
                content: row.get(4)?,
                created_by: row.get(5)?,
                created_at: row.get(6)?,
                modified_at: row.get(7)?,
                priority: row.get(8)?,
            })
        })?;

        rows.collect()
    }

    /// Delete a note by ID
    pub fn delete_note(&self, id: &str, generations: Option<&[String]>) -> SqlResult<()> {
        let mut guard = self.conn.lock();
        let conn = guard.transaction()?;
        conn.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
        conn.execute(
            "DELETE FROM tag_assignments WHERE target_type = 'note' AND target_id = ?1",
            params![id],
        )?;
        mark_change(&conn, generations, "note", id, true, &[], None)?;
        conn.commit()
    }

    // ========================================================================
    // Tag Operations
    // ========================================================================

    /// Insert or update a tag definition
    pub fn upsert_tag(&self, t: &DbTag) -> SqlResult<()> {
        self.upsert_tag_for_snapshot(t, None)
    }

    pub fn upsert_tag_for_snapshot(
        &self,
        t: &DbTag,
        generations: Option<&[String]>,
    ) -> SqlResult<()> {
        let mut guard = self.conn.lock();
        let conn = guard.transaction()?;
        conn.execute(
            "INSERT INTO tags (id, name, color, description, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                color = excluded.color,
                description = excluded.description",
            params![t.id, t.name, t.color, t.description, t.created_at],
        )?;
        mark_change(&conn, generations, "tag", &t.id, false, &[], None)?;
        conn.commit()
    }

    /// Get all tags
    pub fn get_tags(&self) -> SqlResult<Vec<DbTag>> {
        let conn = self.conn.lock();
        let mut stmt = conn
            .prepare("SELECT id, name, color, description, created_at FROM tags ORDER BY name")?;

        let rows = stmt.query_map([], |row| {
            Ok(DbTag {
                id: row.get(0)?,
                name: row.get(1)?,
                color: row.get(2)?,
                description: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;

        rows.collect()
    }

    /// Assign a tag to a target
    pub fn assign_tag(&self, assignment: &DbTagAssignment) -> SqlResult<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT OR IGNORE INTO tag_assignments (tag_id, target_type, target_id, assigned_at, assigned_by)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                assignment.tag_id,
                assignment.target_type,
                assignment.target_id,
                assignment.assigned_at,
                assignment.assigned_by,
            ],
        )?;
        Ok(())
    }

    /// Remove a tag assignment
    pub fn remove_tag(&self, tag_id: &str, target_type: &str, target_id: &str) -> SqlResult<()> {
        let conn = self.conn.lock();
        conn.execute(
            "DELETE FROM tag_assignments WHERE tag_id = ?1 AND target_type = ?2 AND target_id = ?3",
            params![tag_id, target_type, target_id],
        )?;
        Ok(())
    }

    /// Get tags for a specific target
    pub fn get_tags_for_target(&self, target_type: &str, target_id: &str) -> SqlResult<Vec<DbTag>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT t.id, t.name, t.color, t.description, t.created_at
             FROM tags t
             INNER JOIN tag_assignments ta ON t.id = ta.tag_id
             WHERE ta.target_type = ?1 AND ta.target_id = ?2
             ORDER BY t.name",
        )?;

        let rows = stmt.query_map(params![target_type, target_id], |row| {
            Ok(DbTag {
                id: row.get(0)?,
                name: row.get(1)?,
                color: row.get(2)?,
                description: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;

        rows.collect()
    }

    /// Delete a tag and all its assignments
    pub fn delete_tag(&self, id: &str, generations: Option<&[String]>) -> SqlResult<()> {
        let mut guard = self.conn.lock();
        let conn = guard.transaction()?;
        conn.execute("DELETE FROM tag_assignments WHERE tag_id = ?1", params![id])?;
        conn.execute("DELETE FROM tags WHERE id = ?1", params![id])?;
        mark_change(&conn, generations, "tag", id, true, &[], None)?;
        conn.commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generations() -> [String; 2] {
        [
            r#"["case","initial"]"#.into(),
            r#"["case","saving"]"#.into(),
        ]
    }

    fn tag() -> DbTag {
        DbTag {
            id: "t".into(),
            name: "Review".into(),
            color: "#f00".into(),
            description: None,
            created_at: "a".into(),
        }
    }

    // Run the same test binary as a child, skipping SQLite close and all
    // destructors. Only the parent creates the temporary workspace.
    #[test]
    fn annotation_wal_recovery_after_abrupt_exit() {
        const CHILD: &str = "CORE_TEST_ANNOTATION_WAL_DIR";
        let tokens = generations();
        if let Some(directory) = std::env::var_os(CHILD) {
            let db = ProjectDatabase::open_for_project(
                &std::path::PathBuf::from(directory).join("case.ffxdb"),
                "case",
            )
            .unwrap();
            db.conn
                .lock()
                .execute_batch("PRAGMA wal_autocheckpoint=0")
                .unwrap();
            assert!(db.recover_annotations(&tokens[0]).unwrap().is_none());
            let mut bookmark = DbBookmark {
                id: "b".into(),
                target_type: "file".into(),
                target_path: "/disk/image.E01/item".into(),
                name: "initial".into(),
                created_by: "alice".into(),
                created_at: "a".into(),
                color: None,
                notes: None,
                context: Some(r#"{"offset":12345}"#.into()),
            };
            db.upsert_bookmark(&bookmark).unwrap();
            bookmark.name = "committed".into();
            db.upsert_bookmark_for_snapshot(&bookmark, Some(&tokens), &["Review".into()])
                .unwrap();
            let note = DbNote {
                id: "n".into(),
                target_type: "general".into(),
                target_path: None,
                title: "Title".into(),
                content: "à".repeat(17000),
                created_by: "alice".into(),
                created_at: "a".into(),
                modified_at: "b".into(),
                priority: None,
            };
            let context = HashMap::from([("offset".into(), serde_json::json!(8))]);
            db.upsert_note(&note, Some(&tokens), &["tag 2".into()], Some(&context))
                .unwrap();
            db.upsert_tag_for_snapshot(&tag(), Some(&tokens)).unwrap();
            db.conn
                .lock()
                .execute_batch("BEGIN IMMEDIATE; UPDATE bookmarks SET name='uncommitted'")
                .unwrap();
            std::process::exit(74);
        }
        let temp = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "storage::project_db::bookmarks::tests::annotation_wal_recovery_after_abrupt_exit",
                "--nocapture",
            ])
            .env(CHILD, temp.path())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(74));
        assert!(temp.path().join("case.ffxdb-wal").metadata().unwrap().len() > 0);
        let path = temp.path().join("case.ffxdb");
        let db = ProjectDatabase::open_for_project(&path, "case").unwrap();
        for token in &tokens {
            let recovered = db.recover_annotations(token).unwrap().unwrap();
            assert_eq!(recovered.bookmarks[0].name, "committed");
            assert_eq!(recovered.bookmarks[0].tags, ["Review"]);
            assert_eq!(
                recovered.bookmarks[0].context.as_ref().unwrap()["offset"],
                12345
            );
            assert_eq!(recovered.notes[0].content, "à".repeat(17000));
            assert_eq!(recovered.notes[0].tags, ["tag 2"]);
            assert_eq!(recovered.notes[0].context.as_ref().unwrap()["offset"], 8);
            assert_eq!(recovered.tags[0].name, "Review");
        }
        let later = db
            .recover_annotations(r#"["case","later"]"#)
            .unwrap()
            .unwrap();
        assert!(later.bookmarks.is_empty() && later.notes.is_empty() && later.tags.is_empty());
        db.delete_bookmark("b", Some(&tokens)).unwrap();
        db.delete_note("n", Some(&tokens)).unwrap();
        db.delete_tag("t", Some(&tokens)).unwrap();
        drop(db);
        let db = ProjectDatabase::open_for_project(&path, "case").unwrap();
        let recovered = db.recover_annotations(&tokens[0]).unwrap().unwrap();
        assert!(
            recovered.bookmarks.is_empty()
                && recovered.notes.is_empty()
                && recovered.tags.is_empty()
        );
        assert_eq!(recovered.deleted.bookmarks, ["b"]);
        assert_eq!(recovered.deleted.notes, ["n"]);
        assert_eq!(recovered.deleted.tags, ["t"]);
    }

    #[test]
    fn failed_marker_write_or_wrong_project_rolls_back_mutation() {
        let temp = tempfile::tempdir().unwrap();
        let db =
            ProjectDatabase::open_for_project(&temp.path().join("case.ffxdb"), "case").unwrap();
        let tokens = generations();
        db.upsert_tag_for_snapshot(&tag(), Some(&tokens)).unwrap();
        db.assign_tag(&DbTagAssignment {
            tag_id: "t".into(),
            target_type: "note".into(),
            target_id: "n".into(),
            assigned_at: "a".into(),
            assigned_by: "alice".into(),
        })
        .unwrap();
        assert!(db
            .delete_tag("t", Some(&[r#"["other","initial"]"#.into()]))
            .is_err());
        db.conn
            .lock()
            .execute_batch(
                "CREATE TRIGGER fail_marker BEFORE UPDATE ON annotation_recovery
             BEGIN SELECT RAISE(ABORT, 'simulated transaction failure'); END",
            )
            .unwrap();
        assert!(db.delete_tag("t", Some(&tokens)).is_err());
        assert_eq!(db.get_tags_for_target("note", "n").unwrap()[0].id, "t");
        let recovered = db.recover_annotations(&tokens[0]).unwrap().unwrap();
        assert!(recovered.deleted.tags.is_empty());
        assert_eq!(recovered.tags[0].name, "Review");
        // A missing live row is corruption, never a reason to silently infer a delete.
        db.conn.lock().execute_batch("DELETE FROM tags").unwrap();
        assert!(db.recover_annotations(&tokens[0]).is_err());
    }
}
