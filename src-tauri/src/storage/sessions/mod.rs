// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Own the database map and lock discipline shared by open, close, Save As
//! and per-window reads and writes. No Tauri handles are required.

mod save_as;
pub(crate) use save_as::save_project_as;

use crate::project_db::ProjectDatabase;
use parking_lot::Mutex;
use rusqlite::params;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use tracing::{info, warn};

// =============================================================================
// Per-Window Project Database State
// =============================================================================

/// Project databases keyed by window label.
///
/// Each Tauri window can have its own project open independently.
/// When a command is invoked, Tauri automatically injects the calling
/// window — its label is used to look up the correct database.
static PROJECT_DBS: LazyLock<Mutex<HashMap<String, ProjectDatabase>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn manifest_pins(label: &str) -> Result<HashMap<String, String>, String> {
    match PROJECT_DBS.lock().get(label) {
        None => Ok(Default::default()),
        Some(db) => db
            .manifest_pins()
            .map_err(|e| format!("Cannot load project acquisition records: {e}")),
    }
}

/// Helper: execute a closure with the project database for a specific window.
pub(crate) fn with_project_db<F, T>(window_label: &str, f: F) -> Result<T, String>
where
    F: FnOnce(&ProjectDatabase) -> rusqlite::Result<T>,
{
    let guard = PROJECT_DBS.lock();
    match guard.get(window_label) {
        Some(db) => f(db).map_err(|e| format!("Project DB error: {}", e)),
        None => Err("No project database is open. Open or create a project first.".to_string()),
    }
}

/// Helper: execute a closure with the project database for a specific window
/// when the closure needs to return a custom `Result<T, String>`.
pub(crate) fn with_project_db_result<F, T>(window_label: &str, f: F) -> Result<T, String>
where
    F: FnOnce(&ProjectDatabase) -> Result<T, String>,
{
    let guard = PROJECT_DBS.lock();
    match guard.get(window_label) {
        Some(db) => f(db),
        None => Err("No project database is open. Open or create a project first.".to_string()),
    }
}

pub(crate) fn open(label: String, cffx_path: String) -> Result<String, String> {
    let t0 = std::time::Instant::now();
    let cffx = PathBuf::from(&cffx_path);
    let db_path = ProjectDatabase::db_path_for_project(&cffx);

    let is_new = !db_path.exists();
    info!(window = %label, "project_db_open: starting (is_new: {}, path: {})", is_new, db_path.display());

    let db =
        ProjectDatabase::open(&db_path).map_err(|e| format!("Failed to open project DB: {}", e))?;
    info!(window = %label, "project_db_open: ProjectDatabase::open took {:?}", t0.elapsed());

    // Use the same resolved project state as the UI so .ffxdb evidence IDs
    // and paths stay aligned with project_load().
    match load_project_states_for_db_open(&cffx) {
        Ok(Some((raw_project, resolved_project))) => {
            if is_new {
                if let Err(e) = db.migrate_from_project(&resolved_project) {
                    warn!("Migration from .cffx had errors: {}", e);
                }
            } else if let Err(e) =
                repair_existing_project_db_paths(&db, &raw_project, &resolved_project)
            {
                warn!("Existing .ffxdb path repair had errors: {}", e);
            }
        }
        Ok(None) => {}
        Err(e) => warn!("Could not prepare .cffx migration data: {}", e),
    }

    let db_path_str = db_path.to_string_lossy().to_string();
    info!(window = %label, "Project DB opened: {} (new: {})", db_path_str, is_new);

    // Start project-scoped audit logging alongside the project files
    if let Some(project_dir) = db_path.parent() {
        crate::logging::set_project_log_dir(project_dir);
    }

    // Store keyed by the calling window's label
    let old_db = {
        let mut guard = PROJECT_DBS.lock();
        guard.insert(label.clone(), db)
    };
    if let Some(old_db) = old_db {
        match old_db.wal_checkpoint() {
            Ok((log_size, frames)) => {
                info!(
                    window = %label,
                    "Previous project DB checkpointed before replacement: {} log pages, {} frames checkpointed",
                    log_size,
                    frames
                );
            }
            Err(e) => {
                warn!(
                    window = %label,
                    "Previous project DB checkpoint before replacement failed (non-fatal): {}",
                    e
                );
            }
        }
    }

    Ok(db_path_str)
}

fn load_project_states_for_db_open(
    cffx: &Path,
) -> Result<Option<(crate::project::FFXProject, crate::project::FFXProject)>, String> {
    let content = crate::project::read_project_json_with_limit(cffx, "project file")?;
    let raw_project = serde_json::from_str::<crate::project::FFXProject>(&content)
        .map_err(|e| format!("Failed to parse project file: {e}"))?;
    let path = cffx.to_string_lossy();
    let result = crate::project::load_project(path.as_ref());

    if result.success {
        Ok(result
            .project
            .map(|resolved_project| (raw_project, resolved_project)))
    } else {
        Err(result
            .error
            .unwrap_or_else(|| "project_load failed without an error message".to_string()))
    }
}

fn repair_existing_project_db_paths(
    db: &ProjectDatabase,
    raw_project: &crate::project::FFXProject,
    resolved_project: &crate::project::FFXProject,
) -> rusqlite::Result<usize> {
    let Some(raw_cache) = raw_project.evidence_cache.as_ref() else {
        return Ok(0);
    };
    let Some(resolved_cache) = resolved_project.evidence_cache.as_ref() else {
        return Ok(0);
    };

    let conn = db.conn.lock();
    conn.execute_batch("BEGIN IMMEDIATE")?;

    let repair_result = (|| -> rusqlite::Result<usize> {
        let mut repaired = 0usize;

        for (raw_file, resolved_file) in raw_cache
            .discovered_files
            .iter()
            .zip(resolved_cache.discovered_files.iter())
        {
            if raw_file.path == resolved_file.path {
                continue;
            }

            conn.execute(
                "INSERT INTO evidence_files (id, path, filename, container_type, total_size, segment_count, discovered_at, created, modified)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(path) DO UPDATE SET
                filename = excluded.filename,
                container_type = excluded.container_type,
                total_size = excluded.total_size,
                segment_count = excluded.segment_count,
                created = COALESCE(excluded.created, evidence_files.created),
                modified = COALESCE(excluded.modified, evidence_files.modified)",
                params![
                    resolved_file.path,
                    resolved_file.path,
                    resolved_file.filename,
                    resolved_file.container_type,
                    resolved_file.size as i64,
                    resolved_file.segment_count as i64,
                    resolved_cache.cached_at,
                    resolved_file.created,
                    resolved_file.modified,
                ],
            )?;

            let legacy_ids =
                legacy_evidence_ids_for_path(&conn, &raw_file.path, &resolved_file.path)?;
            let old_id = &raw_file.path;
            let new_id = &resolved_file.path;
            for legacy_id in &legacy_ids {
                conn.execute(
                    "UPDATE hashes SET file_id = ?2 WHERE file_id = ?1",
                    params![legacy_id, new_id],
                )?;
                conn.execute(
                    "UPDATE artifacts SET evidence_file_id = ?2 WHERE evidence_file_id = ?1",
                    params![legacy_id, new_id],
                )?;
                conn.execute(
                    "UPDATE source_analyses SET evidence_file_id = ?2 WHERE evidence_file_id = ?1",
                    params![legacy_id, new_id],
                )?;
                db.audit_coc_path_repair(&conn, legacy_id, new_id)?;
                conn.execute(
                    "UPDATE coc_items SET evidence_file_id = ?2 WHERE evidence_file_id = ?1",
                    params![legacy_id, new_id],
                )?;
                conn.execute(
                    "UPDATE collected_items SET evidence_file_id = ?2 WHERE evidence_file_id = ?1",
                    params![legacy_id, new_id],
                )?;
                conn.execute(
                    "UPDATE evidence_data_alternatives SET evidence_file_id = ?2 WHERE evidence_file_id = ?1",
                    params![legacy_id, new_id],
                )?;
            }
            conn.execute(
                "UPDATE hashes SET source_id = ?2 WHERE source_id = ?1",
                params![old_id, new_id],
            )?;
            conn.execute(
                "UPDATE artifacts SET source_id = ?2 WHERE source_id = ?1",
                params![old_id, new_id],
            )?;
            conn.execute(
                "UPDATE source_analyses SET source_id = ?2 WHERE source_id = ?1",
                params![old_id, new_id],
            )?;
            conn.execute(
                "UPDATE collected_items SET source_id = ?2 WHERE source_id = ?1",
                params![old_id, new_id],
            )?;
            for legacy_id in legacy_ids {
                conn.execute(
                    "DELETE FROM evidence_files WHERE id = ?1 AND id <> ?2",
                    params![legacy_id, new_id],
                )?;
            }

            repaired += 1;
        }

        Ok(repaired)
    })();

    match repair_result {
        Ok(repaired) => {
            conn.execute_batch("COMMIT")?;
            Ok(repaired)
        }
        Err(err) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(err)
        }
    }
}

fn legacy_evidence_ids_for_path(
    conn: &rusqlite::Connection,
    raw_path: &str,
    resolved_path: &str,
) -> rusqlite::Result<Vec<String>> {
    let mut ids = Vec::new();
    let mut stmt = conn.prepare("SELECT id FROM evidence_files WHERE path = ?1 OR id = ?1")?;
    let rows = stmt.query_map(params![raw_path], |row| row.get::<_, String>(0))?;
    for row in rows {
        let id = row?;
        if id != resolved_path && !ids.contains(&id) {
            ids.push(id);
        }
    }
    if !ids.iter().any(|id| id == raw_path) {
        ids.push(raw_path.to_string());
    }
    Ok(ids)
}

pub(crate) fn is_open(label: &str) -> bool {
    PROJECT_DBS.lock().contains_key(label)
}

/// Return ownership to the caller for checkpointing after releasing the lock.
/// Only the last window closing an active case can release shared VFS readers.
/// Run the cancellation hook before removing the database while holding the session lock.
pub(crate) fn take(label: &str, on_close: impl FnOnce(&str)) -> (Option<ProjectDatabase>, bool) {
    let mut guard = PROJECT_DBS.lock();
    on_close(label);
    let db = guard.remove(label);
    let last = db.is_some() && guard.is_empty();
    (db, last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{CachedDiscoveredFile, EvidenceCache, FFXProject};
    use crate::project_db::{DbEvidenceFile, DbProjectHash};

    #[test]
    fn legacy_json_and_window_state_survive_save_and_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("original.cffx");
        // An existing on-disk contract, independent of the current serializer.
        let fixture = br#"{
            "version": 2,
            "project_id": "compatibility",
            "name": "Example",
            "created_at": "2026-01-01T00:00:00Z",
            "saved_at": "2026-01-01T00:00:00Z",
            "root_path": ".",
            "db_path": "original.ffxdb",
            "notes": [{
                "id":"n1","title":"Initial review","content":"recorded",
                "created_by":"examiner","created_at":"2026-01-01T00:00:00Z",
                "modified_at":"2026-01-01T00:00:00Z","target_type":"project"
            }]
        }"#;
        std::fs::write(&manifest, fixture).unwrap();
        let path = manifest.to_str().unwrap();
        let first = "compatibility-first";
        let second = "compatibility-second";
        let db = open(first.into(), path.into()).unwrap();
        assert_eq!(Path::new(&db), manifest.with_extension("ffxdb"));
        open(
            second.into(),
            dir.path().join("empty.cffx").to_str().unwrap().into(),
        )
        .unwrap();
        assert!(with_project_db(second, |db| db.get_notes())
            .unwrap()
            .is_empty());
        let original = crate::project::load_project(path).project.unwrap();
        assert_eq!(original.project_id, "compatibility");
        assert!(crate::project::save_project(&original, Some(path)).success);
        drop(take(first, |_| {}));
        assert!(!is_open(first));
        assert!(is_open(second));
        open(first.into(), path.into()).unwrap();
        let records = with_project_db(first, |db| db.get_notes()).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(
            (records[0].id.as_str(), records[0].content.as_str()),
            ("n1", "recorded")
        );
        let reopened = crate::project::load_project(path).project.unwrap();
        assert_eq!(reopened.project_id, original.project_id);
        assert_eq!(reopened.db_path, original.db_path);
        drop(take(first, |_| {}));
        drop(take(second, |_| {}));
        crate::logging::clear_project_log();
    }

    #[test]
    fn db_migration_project_loader_resolves_relative_evidence_paths() {
        let temp_dir = tempfile::TempDir::new().unwrap();
        let project_path = temp_dir.path().join("case.cffx");
        let evidence_path = temp_dir.path().join("1.Evidence").join("drive.E01");
        std::fs::create_dir_all(evidence_path.parent().unwrap()).unwrap();
        std::fs::write(&evidence_path, b"ewf").unwrap();

        let mut project = FFXProject::new(".");
        project.name = "case".to_string();
        project.evidence_cache = Some(EvidenceCache {
            discovered_files: vec![CachedDiscoveredFile {
                path: "./1.Evidence/drive.E01".to_string(),
                filename: "drive.E01".to_string(),
                container_type: "EnCase (E01)".to_string(),
                size: 3,
                segment_count: 1,
                created: None,
                modified: None,
            }],
            cached_at: "2026-07-05T00:00:00Z".to_string(),
            valid: true,
            ..EvidenceCache::default()
        });
        std::fs::write(&project_path, serde_json::to_string(&project).unwrap()).unwrap();

        let (_, resolved) = load_project_states_for_db_open(&project_path)
            .unwrap()
            .unwrap();
        let resolved_path = &resolved.evidence_cache.as_ref().unwrap().discovered_files[0].path;

        let expected_path = evidence_path.canonicalize().unwrap();
        assert_eq!(Path::new(resolved_path), expected_path.as_path());
        assert!(Path::new(resolved_path).is_absolute());
    }

    #[test]
    fn existing_db_path_repair_rekeys_evidence_and_hash_records() {
        let temp_dir = tempfile::TempDir::new().unwrap();
        let db_path = temp_dir.path().join("case.ffxdb");
        let db = ProjectDatabase::open(&db_path).unwrap();

        let relative_path = "./1.Evidence/drive.E01";
        let absolute_path = temp_dir
            .path()
            .join("1.Evidence")
            .join("drive.E01")
            .to_string_lossy()
            .to_string();

        let legacy_generated_id = "ev_1Evidencedrive";
        db.upsert_evidence_file(&DbEvidenceFile {
            id: legacy_generated_id.to_string(),
            path: relative_path.to_string(),
            filename: "drive.E01".to_string(),
            container_type: "EnCase (E01)".to_string(),
            total_size: 3,
            segment_count: 1,
            discovered_at: "2026-07-05T00:00:00Z".to_string(),
            created: None,
            modified: None,
        })
        .unwrap();
        db.insert_hash(&DbProjectHash {
            id: "hash-1".to_string(),
            file_id: legacy_generated_id.to_string(),
            source_id: Some(relative_path.to_string()),
            source_ref_json: None,
            algorithm: "MD5".to_string(),
            hash_value: "d41d8cd98f00b204e9800998ecf8427e".to_string(),
            computed_at: "2026-07-05T00:00:00Z".to_string(),
            segment_index: None,
            segment_name: None,
            source: "computed".to_string(),
        })
        .unwrap();

        db.conn.lock().execute(
            "INSERT INTO coc_items (id,coc_number,evidence_file_id,case_number,evidence_id,
             description,item_type,condition,acquisition_date,entered_custody_date,
             submitted_by,received_by,created_at,modified_at,status,locked_at,locked_by)
             VALUES ('coc-1','COC-1',?1,'case','E1','Drive','Disk','Sealed','2026-07-05','2026-07-05',
             'A','B','2026-07-05','2026-07-05','locked','2026-07-05','B')",
            [legacy_generated_id],
        ).unwrap();
        let mut raw_project = FFXProject::new(".");
        raw_project.evidence_cache = Some(EvidenceCache {
            discovered_files: vec![CachedDiscoveredFile {
                path: relative_path.to_string(),
                filename: "drive.E01".to_string(),
                container_type: "EnCase (E01)".to_string(),
                size: 3,
                segment_count: 1,
                created: None,
                modified: None,
            }],
            cached_at: "2026-07-05T00:00:00Z".to_string(),
            valid: true,
            ..EvidenceCache::default()
        });
        let mut resolved_project = raw_project.clone();
        resolved_project
            .evidence_cache
            .as_mut()
            .unwrap()
            .discovered_files[0]
            .path = absolute_path.clone();

        assert_eq!(
            repair_existing_project_db_paths(&db, &raw_project, &resolved_project).unwrap(),
            1
        );
        assert!(db
            .get_evidence_file_by_path(relative_path)
            .unwrap()
            .is_none());
        let stale_count: i64 = db
            .conn
            .lock()
            .query_row(
                "SELECT COUNT(*) FROM evidence_files WHERE id = ?1",
                params![legacy_generated_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stale_count, 0);
        let custody = db.get_coc_items(None).unwrap().pop().unwrap();
        assert_eq!(custody.evidence_file_id.as_ref(), Some(&absolute_path));
        assert_eq!(custody.status, "locked");
        assert_eq!(custody.locked_by.as_deref(), Some("B"));
        let events = db.get_coc_audit_log(Some("coc-1")).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "evidence_link_repaired");
        assert_eq!(events[0].performed_by, "CORE");
        let details: serde_json::Value =
            serde_json::from_str(events[0].details_json.as_ref().unwrap()).unwrap();
        assert_eq!(details["oldEvidenceFileId"], legacy_generated_id);
        assert_eq!(details["newEvidenceFileId"], absolute_path);
        assert!(db
            .get_evidence_file_by_path(&absolute_path)
            .unwrap()
            .is_some());
        assert_eq!(
            db.lookup_hash_by_path(&absolute_path, "MD5").unwrap(),
            Some((
                "d41d8cd98f00b204e9800998ecf8427e".to_string(),
                "computed".to_string()
            ))
        );
    }
}
