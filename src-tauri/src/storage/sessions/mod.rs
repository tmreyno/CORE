// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Own the database map and lock discipline shared by open, close, Save As
//! and per-window reads and writes. No Tauri handles are required.

mod ownership;
mod save_as;
#[cfg(test)]
pub(crate) use ownership::lock_case;
pub(crate) use ownership::{OpeningWindow, ProjectOwner};
pub(crate) use save_as::{claim_new_destination, WindowSave};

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

pub(crate) fn open_checked(
    opening: OpeningWindow,
    cffx_path: String,
    expected_project_id: Option<String>,
    expected_saved_at: Option<String>,
    expected_generation: Option<String>,
    recover: impl FnOnce(&ProjectDatabase) -> Result<(), String>,
) -> Result<String, String> {
    opening.check()?;
    let label = &opening.label;
    let t0 = std::time::Instant::now();
    let cffx = PathBuf::from(&cffx_path);
    let db_path = ProjectDatabase::db_path_for_project(&cffx);

    let lock = opening.lease(&cffx)?;
    let (raw_project, resolved_project, digest) =
        load_project_states_for_db_open(&cffx)?.ok_or("No project in the manifest")?;
    let generation = resolved_project
        .custom_data
        .as_ref()
        .and_then(|map| map.get("annotation_generation"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    if expected_generation
        .as_deref()
        .is_some_and(|v| v != generation)
        || expected_saved_at.is_some_and(|stamp| stamp != resolved_project.saved_at)
        || expected_project_id.is_some_and(|id| id != resolved_project.project_id)
        || raw_project.project_id != resolved_project.project_id
        || raw_project.saved_at != resolved_project.saved_at
    {
        return Err("Project changed while opening. Reload the case.".into());
    }
    opening.check()?;
    let is_new = !db_path.try_exists().map_err(|e| e.to_string())?;
    if is_new {
        for extension in ["ffxdb-wal", "ffxdb-shm", "ffxdb-journal"] {
            if db_path
                .with_extension(extension)
                .try_exists()
                .map_err(|e| e.to_string())?
            {
                return Err("Missing companion database with orphaned SQLite files. Preserve them for recovery.".into());
            }
        }
    }
    info!(window = %label, "project_db_open: starting (is_new: {}, path: {})", is_new, db_path.display());

    let mut db = ProjectDatabase::open_for_project(&db_path, &resolved_project.project_id)
        .map_err(|e| format!("Failed to open project DB: {}", e))?;
    db.window_lock = Some((cffx.clone(), lock));
    db.manifest_digest = Some(digest);
    info!(window = %label, "project_db_open: ProjectDatabase::open took {:?}", t0.elapsed());

    // A failed initial import is retried in full. Never install a partial DB.
    let importing: bool = db
        .conn
        .lock()
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_meta WHERE key='pending_cffx_import')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Cannot check database import state: {e}"))?;
    if importing {
        db.migrate_from_project(&resolved_project)
            .map_err(|e| format!("Cannot import project into database: {e}"))?;
    } else {
        repair_existing_project_db_paths(&db, &raw_project, &resolved_project)
            .map_err(|e| format!("Cannot reconcile project database paths: {e}"))?;
    }
    recover(&db)?;

    let db_path_str = db_path.to_string_lossy().to_string();
    let old_db = opening.install(&cffx, db)?;
    info!(window = %label, "Project DB opened: {} (new: {})", db_path_str, is_new);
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
) -> Result<
    Option<(
        crate::project::FFXProject,
        crate::project::FFXProject,
        [u8; 32],
    )>,
    String,
> {
    let content = crate::project::read_project_json_with_limit(cffx, "project file")?;
    let raw_project = crate::project::parse_manifest(&content)
        .map_err(|e| format!("Failed to parse project file: {e}"))?;
    let path = cffx.to_string_lossy();
    let result = crate::project::load_project(path.as_ref());

    if result.success {
        Ok(result.project.map(|resolved_project| {
            (
                raw_project,
                resolved_project,
                crate::project::snapshot_digest(content.as_bytes()),
            )
        }))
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

#[cfg(test)]
pub(crate) fn replace_test_database(
    label: &str,
    next: Option<ProjectDatabase>,
) -> Option<ProjectDatabase> {
    let mut windows = PROJECT_DBS.lock();
    match next {
        Some(db) => windows.insert(label.to_owned(), db),
        None => windows.remove(label),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{CachedDiscoveredFile, EvidenceCache, FFXProject};
    use crate::project_db::{DbEvidenceFile, DbProjectHash};

    fn open(opening: OpeningWindow, cffx_path: String) -> Result<String, String> {
        open_checked(opening, cffx_path, None, None, None, |_| Ok(()))
    }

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
        let db = open(OpeningWindow::begin(first).unwrap(), path.into()).unwrap();
        assert_eq!(Path::new(&db), manifest.with_extension("ffxdb"));
        let second_manifest = dir.path().join("empty.cffx");
        let second_project = FFXProject::new(".");
        assert!(crate::project::save_project(&second_project, second_manifest.to_str()).success);
        open(
            OpeningWindow::begin(second).unwrap(),
            second_manifest.to_str().unwrap().into(),
        )
        .unwrap();
        assert!(with_project_db(second, |db| db.get_notes())
            .unwrap()
            .is_empty());
        let original = crate::project::load_project(path).project.unwrap();
        assert_eq!(original.project_id, "compatibility");
        assert!(crate::project::save_project(&original, Some(path)).success);
        drop(OpeningWindow::detach(first));
        assert!(!is_open(first));
        assert!(is_open(second));
        open(OpeningWindow::begin(first).unwrap(), path.into()).unwrap();
        let records = with_project_db(first, |db| db.get_notes()).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(
            (records[0].id.as_str(), records[0].content.as_str()),
            ("n1", "recorded")
        );
        let reopened = crate::project::load_project(path).project.unwrap();
        assert_eq!(reopened.project_id, original.project_id);
        assert_eq!(reopened.db_path, original.db_path);
        drop(OpeningWindow::detach(first));
        drop(OpeningWindow::detach(second));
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

        let (_, resolved, _) = load_project_states_for_db_open(&project_path)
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
