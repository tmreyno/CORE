//! Bind a native NTFS export to the initiating project before any output is
//! written. Record both terminal rows before returning the result to WebKit.
use crate::common::vfs::export::ExportStatus;
use crate::project::ActivityLogEntry;
use crate::project_db::ProjectDatabase;
use parking_lot::Mutex;
use rusqlite::{params, Connection, OpenFlags, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    project_id: String,
    project_path: PathBuf,
    session_id: String,
    user: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Confirmed {
    #[serde(flatten)]
    status: ExportStatus,
    #[serde(flatten)]
    audit: Receipt,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Failure {
    Plain(String),
    Recorded {
        reason: String,
        #[serde(flatten)]
        audit: Box<Receipt>,
    },
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    #[serde(skip_serializing_if = "Option::is_none")]
    activity: Option<ActivityLogEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    audit_error: Option<String>,
}

#[derive(Deserialize, Serialize, Clone)]
pub(super) struct Attempt {
    pub id: String,
    pub container: String,
    pub root: String,
    pub parent: PathBuf,
    pub stream: Option<String>,
    pub started: String,
}

// Keep the window lease through the last write even if the window closes.
// A reload by the same window can share the lease, so also exclude these
// native workers during reconciliation. Renderer IDs can be reused.
static LIVE: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

struct Binding {
    conn: Connection,
    _lease: Option<Arc<std::fs::File>>,
    token: String,
}

impl Drop for Binding {
    fn drop(&mut self) {
        LIVE.lock().remove(&self.token);
    }
}

#[derive(Deserialize, Serialize)]
struct Pending {
    #[serde(rename = "ntfsExportV1")]
    token: String,
    job: Attempt,
    scope: Scope,
}

// Do not hold a transaction or the window registry lock during the export.
// This existing-file connection stays bound even if a window changes projects.
fn bind(db: &ProjectDatabase, scope: &Scope) -> Result<Binding, String> {
    if db.path() != ProjectDatabase::db_path_for_project(&scope.project_path)
        || scope
            .project_path
            .extension()
            .and_then(|s| s.to_str())
            .is_none_or(|s| !s.eq_ignore_ascii_case("cffx"))
        || scope.project_id.trim().is_empty()
        || scope.session_id.trim().is_empty()
    {
        return Err("The selected project does not own the active export database".into());
    }
    let conn = Connection::open_with_flags(db.path(), OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|e| e.to_string())?;
    let active: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sessions WHERE session_id=?1 AND user=?2 AND ended_at IS NULL)",
        params![scope.session_id, scope.user], |row| row.get(0)
    ).map_err(|e|e.to_string())?;
    if !active {
        return Err("The export session is no longer active".into());
    }
    let token = uuid::Uuid::new_v4().to_string();
    LIVE.lock().insert(token.clone());
    Ok(Binding {
        conn,
        _lease: db.window_lock.as_ref().map(|(_, file)| Arc::clone(file)),
        token,
    })
}

fn confirm_project(scope: &Scope) -> Result<(), String> {
    let text = crate::project::read_project_json_with_limit(&scope.project_path, "export project")?;
    let project = crate::project::parse_manifest(&text).map_err(|e| e.to_string())?;
    if project.project_id != scope.project_id {
        return Err("The export project identifier changed".into());
    }
    Ok(())
}

/// Called only under the case lease. Use the original intent, never infer a
/// successful export from files on disk. Never follow or remove a saved path.
pub(crate) fn recover(db: &ProjectDatabase) -> rusqlite::Result<()> {
    let mut conn = db.conn.lock();
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let jobs = {
        let mut stmt = tx.prepare(
            "SELECT id, destination, options_json FROM export_history
             WHERE export_type='ntfs' AND status='in_progress' AND options_json IS NOT NULL",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (id, destination, options) in jobs {
        let Ok(saved) = serde_json::from_str::<Pending>(&options) else {
            continue;
        };
        if id != saved.job.id || LIVE.lock().contains(&saved.token) {
            continue;
        }
        saved.job.record(
            &tx,
            &saved.scope,
            None,
            Some(Path::new(&destination)),
            &options,
        )?;
    }
    tx.commit()
}

type Track<'a> = dyn FnMut(&Path) -> Result<(), String> + 'a;

impl Attempt {
    fn begin(&self, binding: &Binding, scope: &Scope) -> Result<String, String> {
        let options = serde_json::to_string(&Pending {
            token: binding.token.clone(),
            job: self.clone(),
            scope: scope.clone(),
        })
        .map_err(|e| e.to_string())?;
        let source = format!("{}::{}", self.container, self.root);
        let inserted = binding.conn.execute(
            "INSERT INTO export_history (id,export_type,source_paths_json,destination,started_at,initiated_by,status,options_json)
             SELECT ?1,'ntfs',?2,?3,?4,?5,'in_progress',?6
             WHERE NOT EXISTS (SELECT 1 FROM activity_log WHERE id=?1)
             AND EXISTS (SELECT 1 FROM sessions WHERE session_id=?7 AND user=?5 AND ended_at IS NULL)",
            params![self.id,json!([source]).to_string(),self.parent.to_string_lossy(),self.started,scope.user,options,scope.session_id],
        ).map_err(|e| e.to_string())?;
        if inserted != 1 {
            return Err("Could not record NTFS export start".into());
        }
        Ok(options)
    }

    pub(super) fn extract(
        &self,
        image: &dyn crate::common::vfs::VirtualFileSystem,
        flag: &std::sync::atomic::AtomicBool,
        track: &mut Track<'_>,
        mut progress: impl FnMut(&ExportStatus),
    ) -> Result<ExportStatus, String> {
        use std::sync::atomic::Ordering;
        let mut staged = None;
        let result = crate::common::vfs::export::export_ntfs_selection(
            image,
            &self.root,
            &self.parent,
            Some(&self.container),
            self.stream.as_deref(),
            || flag.load(Ordering::Relaxed),
            |status| {
                // The first callback precedes reading or publishing any stream.
                if staged
                    .get_or_insert_with(|| track(&status.directory))
                    .is_err()
                {
                    flag.store(true, Ordering::Relaxed);
                    return;
                }
                progress(status);
            },
        );
        staged.transpose()?;
        result
    }

    pub(super) fn run(
        self,
        label: &str,
        scope: Option<Scope>,
        worker: impl FnOnce(&Self, &mut Track<'_>) -> Result<ExportStatus, String>,
    ) -> Result<Confirmed, Failure> {
        let log = scope.as_ref().map(|s| {
            crate::commands::project_db::with_project_db_result(label, |db| bind(db, s)).and_then(
                |conn| {
                    confirm_project(s)?;
                    Ok(conn)
                },
            )
        });
        self.finish(scope, log, worker)
    }

    fn finish(
        self,
        scope: Option<Scope>,
        log: Option<Result<Binding, String>>,
        worker: impl FnOnce(&Self, &mut Track<'_>) -> Result<ExportStatus, String>,
    ) -> Result<Confirmed, Failure> {
        // A supplied project must still be the one that initiated the export.
        // Stop before opening evidence or creating files if the binding failed.
        // A later write failure is different: preserve the worker's real outcome.
        let log = log
            .transpose()
            .and_then(|binding| match (scope.as_ref(), binding) {
                (Some(scope), Some(binding)) => {
                    let options = self.begin(&binding, scope)?;
                    Ok(Some((binding, options)))
                }
                (None, None) => Ok(None),
                _ => Err("Missing export project binding".into()),
            })
            .map_err(|error| Failure::Recorded {
                reason:
                    "Export not started. Reopen the original project and select the source again."
                        .into(),
                audit: Box::new(Receipt {
                    activity: None,
                    audit_error: Some(error),
                }),
            })?;
        let mut partial = None;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            worker(&self, &mut |path| {
                partial = Some(path.to_owned());
                if let Some((binding, options)) = &log {
                    let changed = binding.conn.execute(
                        "UPDATE export_history SET destination=?1 WHERE id=?2 AND export_type='ntfs'
                         AND status='in_progress' AND options_json=?3",
                        params![path.to_string_lossy(), self.id, options],
                    ).map_err(|e| format!("Could not record export directory: {e}"))?;
                    if changed != 1 {
                        return Err("Export history no longer owns this operation".into());
                    }
                }
                Ok(())
            })
        }))
        .unwrap_or_else(|_| Err("Export worker stopped unexpectedly".into()))
        .and_then(|status| {
            if !status.manifest_sha256.as_deref().is_some_and(|h| {
                h.len() == 64
                    && h.bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            }) {
                partial = Some(status.directory);
                return Err("Missing manifest digest".into());
            }
            Ok(status)
        });
        let receipt = match (scope, log) {
            (Some(scope), Some((mut binding, options))) => {
                let recorded = binding.conn.transaction().and_then(|tx| {
                    let activity =
                        self.record(&tx, &scope, Some(&result), partial.as_deref(), &options)?;
                    tx.commit()?;
                    Ok(activity)
                });
                match recorded {
                    Ok(activity) => Receipt {
                        activity: Some(activity),
                        audit_error: None,
                    },
                    Err(error) => {
                        tracing::warn!(operation=%self.id, "NTFS export history write failed: {error}");
                        Receipt {
                            activity: None,
                            audit_error: Some(error.to_string()),
                        }
                    }
                }
            }
            _ => Receipt::default(),
        };
        match result {
            Ok(status) => Ok(Confirmed {
                status,
                audit: receipt,
            }),
            Err(reason) if receipt.activity.is_none() && receipt.audit_error.is_none() => {
                Err(Failure::Plain(reason))
            }
            Err(reason) => Err(Failure::Recorded {
                reason,
                audit: Box::new(receipt),
            }),
        }
    }

    fn record(
        &self,
        tx: &Transaction<'_>,
        scope: &Scope,
        result: Option<&Result<ExportStatus, String>>,
        partial: Option<&Path>,
        pending: &str,
    ) -> rusqlite::Result<ActivityLogEntry> {
        let ended = chrono::Utc::now().to_rfc3339();
        let (status, output, entries, streams, bytes, digest, error) = match result {
            Some(Ok(s)) => (
                "completed",
                s.directory.as_path(),
                s.entries,
                s.streams,
                s.bytes,
                s.manifest_sha256.as_deref(),
                None,
            ),
            Some(Err(e)) => (
                if e == "Export cancelled" {
                    "cancelled"
                } else {
                    "failed"
                },
                partial.unwrap_or(&self.parent),
                0,
                0,
                0,
                None,
                Some(e.as_str()),
            ),
            None => (
                "failed", partial.unwrap_or(&self.parent), 0, 0, 0, None,
                Some("NTFS export interrupted or its final audit was not committed. Preserve the output and independently verify it before use."),
            ),
        };
        let target = format!("{}::{}", self.container, self.root);
        let destination = output.to_string_lossy();
        let mut details = json!({
            "operationId":self.id, "sessionId":scope.session_id, "projectId":scope.project_id,
            "containerPath":self.container, "entryPath":self.root, "stream":self.stream,
            "requestedDestination":self.parent, "destination":destination, "status":status,
            "entries":entries,"streams":streams,"bytes":bytes,
        });
        // Recovery time is known, but the original stop time is not.
        if result.is_none() {
            details["recoveredAt"] = json!(ended);
        }
        if let Some(hash) = digest {
            details["manifestSha256"] = json!(hash);
        }
        if let Some(reason) = error {
            details["error"] = json!(reason);
        }
        let description = format!("NTFS export {status}: {}", self.root);
        let options = details.to_string();
        let entry = ActivityLogEntry {
            id: self.id.clone(),
            timestamp: ended.clone(),
            user: scope.user.clone(),
            category: "export".into(),
            action: "ntfs_export".into(),
            description,
            file_path: Some(target.clone()),
            details: Some(
                serde_json::from_value(details).map_err(|_| rusqlite::Error::InvalidQuery)?,
            ),
        };
        let changed = tx.execute(
            "UPDATE export_history SET destination=?1, completed_at=?2, status=?3, total_files=?4,
             total_bytes=?5, manifest_hash=?6, error=?7, options_json=?8
             WHERE id=?9 AND export_type='ntfs' AND status='in_progress' AND options_json=?10
             AND source_paths_json=?11 AND started_at=?12 AND initiated_by=?13",
            params![
                destination.as_ref(),
                result.map(|_| &ended),
                status,
                streams,
                bytes,
                digest,
                error,
                options,
                self.id,
                pending,
                json!([target]).to_string(),
                self.started,
                scope.user
            ],
        )?;
        if changed != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        let inserted = tx.execute(
            "INSERT INTO activity_log (id,timestamp,user,category,action,description,file_path,details)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![entry.id,entry.timestamp,entry.user,entry.category,entry.action,entry.description,target,options],
        )?;
        if inserted != 1 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        Ok(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, ProjectDatabase, Scope) {
        let tmp = tempfile::tempdir().unwrap();
        let scope = Scope {
            project_id: "case".into(),
            project_path: tmp.path().join("case.cffx"),
            session_id: "session".into(),
            user: "examiner".into(),
        };
        let mut project = crate::project::FFXProject::new(tmp.path().to_str().unwrap());
        project.project_id.clone_from(&scope.project_id);
        std::fs::write(&scope.project_path, serde_json::to_vec(&project).unwrap()).unwrap();
        let db = ProjectDatabase::open(&scope.project_path.with_extension("ffxdb")).unwrap();
        db.conn.lock().execute_batch(
            "INSERT INTO users(username,first_access,last_access) VALUES('examiner','now','now');
             INSERT INTO sessions(session_id,user,started_at,app_version) VALUES('session','examiner','now','1');"
        ).unwrap();
        (tmp, db, scope)
    }

    fn job() -> Attempt {
        Attempt {
            id: "job".into(),
            container: "drive.E01".into(),
            root: "/p/file".into(),
            parent: "out".into(),
            stream: Some("Δstream".into()),
            started: chrono::Utc::now().to_rfc3339(),
        }
    }

    fn success() -> ExportStatus {
        ExportStatus {
            directory: "out/core-export-dir".into(),
            entries: 1,
            streams: 3,
            bytes: 123,
            manifest_sha256: Some("a".repeat(64)),
        }
    }

    // Use the production stream writer and manifest publisher on a synthetic
    // VFS. One full chunk plus a tail allows a deterministic exit mid-stream.
    struct SyntheticFile {
        stop_after_chunk: bool,
    }
    const SIZE: usize = 1024 * 1024 + 31;

    impl crate::common::vfs::VirtualFileSystem for SyntheticFile {
        fn getattr(
            &self,
            path: &str,
        ) -> Result<crate::common::vfs::FileAttr, crate::common::vfs::VfsError> {
            use crate::common::filesystem::ntfs_driver::{NtfsMetadata, NtfsStream};
            assert_eq!(path, "/p/file");
            let mut attr = crate::common::vfs::FileAttr::file(SIZE as u64);
            attr.inode = 42;
            attr.ntfs = Some(Box::new(NtfsMetadata {
                record: 42,
                sequence: 1,
                reference_count: 1,
                standard_information: None,
                file_name: None,
                namespace: None,
                reparse_point: false,
                streams: vec![NtfsStream {
                    name: String::new(),
                    size: attr.size,
                    resident: false,
                    allocated_bytes: None,
                }],
            }));
            Ok(attr)
        }

        fn readdir(
            &self,
            _: &str,
        ) -> Result<Vec<crate::common::vfs::DirEntry>, crate::common::vfs::VfsError> {
            panic!("single file only")
        }

        fn read(
            &self,
            path: &str,
            offset: u64,
            len: usize,
        ) -> Result<Vec<u8>, crate::common::vfs::VfsError> {
            assert_eq!(path, "/p/file");
            assert!(offset + len as u64 <= SIZE as u64);
            if self.stop_after_chunk && offset != 0 {
                std::process::exit(74);
            }
            Ok(vec![0x52; len])
        }
    }

    #[test]
    #[ignore = "only invoked by interrupted_export_is_conservative_and_idempotent"]
    fn interrupted_worker() {
        let Ok(mode) = std::env::var("CORE_TEST_NTFS_INTERRUPTION") else {
            return;
        };
        let dir = std::env::current_dir().unwrap();
        // The parent creates a new disposable case for each process.
        assert_eq!(std::fs::read_to_string(dir.join("scenario")).unwrap(), mode);
        let scope = Scope {
            project_path: dir.join("case.cffx"),
            session_id: "session".into(),
            project_id: "case".into(),
            user: "examiner".into(),
        };
        confirm_project(&scope).unwrap();
        let db = ProjectDatabase::open(&scope.project_path.with_extension("ffxdb")).unwrap();
        let binding = bind(&db, &scope);
        let attempt = Attempt {
            parent: dir,
            stream: None,
            ..job()
        };
        let result = attempt
            .finish(Some(scope), Some(binding), |attempt, track| {
                if mode == "start" {
                    std::process::exit(74);
                }
                let image = SyntheticFile {
                    stop_after_chunk: mode == "stream",
                };
                let status = attempt.extract(&image, &Default::default(), track, |_| {})?;
                if mode == "published" {
                    std::process::exit(74);
                }
                Ok(status)
            })
            .ok()
            .unwrap();
        assert_eq!(mode, "committed");
        assert!(result.audit.activity.is_some());
        // Exercise WAL recovery without orderly close, even on success.
        std::process::exit(74);
    }

    #[test]
    fn interrupted_export_is_conservative_and_idempotent() {
        use sha2::{Digest, Sha256};
        use std::fs;
        for mode in ["start", "stream", "published", "committed"] {
            let (tmp, db, scope) = fixture();
            drop(db);
            fs::write(tmp.path().join("scenario"), mode).unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .current_dir(tmp.path())
                .args([
                    "--exact",
                    "commands::vfs::export_audit::tests::interrupted_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("CORE_TEST_NTFS_INTERRUPTION", mode)
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(74), "{mode}: {output:?}");
            let path = scope.project_path.with_extension("ffxdb");
            let db = ProjectDatabase::open(&path).unwrap();
            let rows = db.get_exports(None).unwrap();
            assert_eq!(rows.len(), 1);
            let row = &rows[0];
            let committed = mode == "committed";
            assert_eq!(
                row.status,
                if committed {
                    "completed"
                } else {
                    "in_progress"
                }
            );
            assert_eq!(
                db.count_activities(None).unwrap(),
                if committed { 1 } else { 0 }
            );
            let base = Path::new(&row.destination);
            let expected_root = tmp.path().canonicalize().unwrap();
            let mut observed = Vec::new();
            if mode == "start" {
                assert_eq!(base.canonicalize().unwrap(), expected_root);
                assert!(!fs::read_dir(base).unwrap().any(|entry| entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("core-export-")));
            } else {
                assert_eq!(
                    base.parent().unwrap().canonicalize().unwrap(),
                    expected_root
                );
                let marker = crate::commands::vfs::vfs_export_status(base.into()).unwrap();
                if mode == "stream" {
                    assert_eq!(marker, "incomplete");
                    assert!(!base.join("tree/file").exists());
                    assert!(!base.join("manifest.jsonl").exists());
                    let mut files = fs::read_dir(base.join("tree")).unwrap();
                    let orphan = files.next().unwrap().unwrap().path();
                    assert!(files.next().is_none());
                    assert_eq!(orphan.extension().unwrap(), "partial");
                    assert_eq!(fs::read(&orphan).unwrap(), vec![0x52; SIZE - 31]);
                    observed.push(orphan);
                    observed.push(base.join("manifest.partial"));
                } else {
                    assert_eq!(marker, "manifest");
                    assert!(!base.join("manifest.partial").exists());
                    assert_eq!(fs::read(base.join("tree/file")).unwrap(), vec![0x52; SIZE]);
                    observed.extend(
                        ["manifest.jsonl", "Export report.txt", "tree/file"]
                            .map(|name| base.join(name)),
                    );
                }
            }
            let snapshot = || {
                observed
                    .iter()
                    .map(|p| Sha256::digest(fs::read(p).unwrap()))
                    .collect::<Vec<_>>()
            };
            let before = snapshot();
            if committed {
                assert_eq!(row.manifest_hash, Some(format!("{:x}", before[0])));
            } else {
                assert!(row.manifest_hash.is_none());
            }
            drop(db);
            for _ in 0..2 {
                let db = ProjectDatabase::open(&path).unwrap();
                recover(&db).unwrap();
                let saved = db.get_exports(None).unwrap();
                assert_eq!(saved.len(), 1);
                let saved = &saved[0];
                let expected = if committed { "completed" } else { "failed" };
                assert_eq!(saved.status, expected);
                assert_eq!(saved.destination, row.destination);
                assert_eq!(saved.manifest_hash, row.manifest_hash);
                assert_eq!(db.count_activities(None).unwrap(), 1);
                let details: String = db.conn.lock().query_row("SELECT details FROM activity_log WHERE id='job' AND action='ntfs_export' AND user='examiner'", [], |r| r.get(0)).unwrap();
                let details: serde_json::Value = serde_json::from_str(&details).unwrap();
                assert_eq!(details["status"], expected);
                assert_eq!(details["sessionId"], "session");
                assert_eq!(details["projectId"], "case");
                assert_eq!(details["destination"], row.destination);
                assert_eq!(saved.completed_at.is_some(), committed);
                assert_eq!(details.get("recoveredAt").is_some(), !committed);
                if !committed {
                    assert!(saved.error.as_deref().unwrap().contains("interrupted"));
                    assert_eq!((saved.total_bytes, saved.total_files), (0, 0));
                    assert!(details.get("manifestSha256").is_none());
                }
                assert_eq!(before, snapshot());
            }
        }
    }

    #[test]
    fn audit_failures_before_content_block_the_worker_or_stream() {
        for before_start in [true, false] {
            let (tmp, db, scope) = fixture();
            let target = tmp.path().join("empty");
            std::fs::create_dir(&target).unwrap();
            let event = if before_start {
                "INSERT"
            } else {
                "UPDATE OF destination"
            };
            db.conn
                .lock()
                .execute_batch(&format!(
                "CREATE TRIGGER stop BEFORE {event} ON export_history WHEN NEW.status='in_progress'
                 BEGIN SELECT RAISE(ABORT, 'history unavailable'); END;"
            ))
                .unwrap();
            let binding = bind(&db, &scope);
            let attempt = Attempt {
                parent: target.clone(),
                stream: None,
                ..job()
            };
            let mut started = false;
            let reply = attempt.finish(Some(scope), Some(binding), |attempt, track| {
                started = true;
                attempt.extract(
                    &SyntheticFile {
                        stop_after_chunk: false,
                    },
                    &Default::default(),
                    track,
                    |_| panic!("must stop before progress"),
                )
            });
            assert_eq!(started, !before_start);
            let wire = serde_json::to_value(reply.err().unwrap()).unwrap();
            assert!(wire.to_string().contains("history unavailable"));
            assert_eq!(std::fs::read_dir(target).unwrap().count(), 0);
            let rows = db.get_exports(None).unwrap();
            if before_start {
                assert!(rows.is_empty());
            } else {
                assert_eq!(rows[0].status, "failed");
                assert!(rows[0].manifest_hash.is_none());
            }
        }
    }

    #[test]
    fn generic_history_cannot_forge_or_erase_pending_native_exports() {
        let (_tmp, db, scope) = fixture();
        let binding = bind(&db, &scope).unwrap();
        job().begin(&binding, &scope).unwrap();
        let mut record = db.get_exports(None).unwrap().remove(0);
        for kind in ["ntfs", "search_jsonl"] {
            db.conn
                .lock()
                .execute("UPDATE export_history SET export_type=?1", [kind])
                .unwrap();
            record.export_type = kind.into();
            record.status = "completed".into();
            record.manifest_hash = Some("a".repeat(64));
            assert!(db.update_export(&record).is_err());
            assert!(db.delete_export(&record.id).is_err());
            let mut forged = record.clone();
            forged.id = "forged".into();
            assert!(db.insert_export(&forged).is_err());
            let rows = db.get_exports(None).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].status, "in_progress");
            assert!(rows[0].manifest_hash.is_none());
        }
    }

    #[test]
    fn legacy_export_uses_the_same_identity_as_project_open() {
        let (_tmp, _db, mut scope) = fixture();
        let mut manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&scope.project_path).unwrap()).unwrap();
        manifest
            .as_object_mut()
            .unwrap()
            .remove("project_id")
            .unwrap();
        let raw = manifest.to_string();
        std::fs::write(&scope.project_path, &raw).unwrap();
        scope.project_id = crate::project::parse_manifest(&raw).unwrap().project_id;
        assert!(scope.project_id.starts_with("legacy-"));
        confirm_project(&scope).unwrap();
        manifest["name"] = json!("another case");
        std::fs::write(&scope.project_path, manifest.to_string()).unwrap();
        assert!(confirm_project(&scope).is_err());
    }

    #[test]
    fn rejects_wrong_case_path_identity_user_and_closed_session() {
        let (_tmp, db, mut scope) = fixture();
        confirm_project(&scope).unwrap();
        scope.project_id = "other".into();
        assert!(confirm_project(&scope).is_err());
        scope.project_id = "case".into();
        scope.project_path.set_file_name("other.cffx");
        assert!(bind(&db, &scope).is_err());
        scope.project_path.set_file_name("case.cffx");
        scope.user = "other".into();
        assert!(bind(&db, &scope).is_err());
        scope.user = "examiner".into();
        db.conn
            .lock()
            .execute("UPDATE sessions SET ended_at='now'", [])
            .unwrap();
        assert!(bind(&db, &scope).is_err());
    }

    #[test]
    fn stale_project_scope_never_starts_the_export_worker() {
        let (_tmp, db, mut scope) = fixture();
        scope.session_id = "closed-session".into();
        let binding = bind(&db, &scope);
        let mut started = false;
        let result = job().finish(Some(scope), Some(binding), |_, _| {
            started = true;
            Ok(success())
        });
        assert!(!started);
        let wire = serde_json::to_value(result.err().unwrap()).unwrap();
        assert!(wire["reason"].as_str().unwrap().contains("not started"));
        assert!(wire["auditError"].as_str().unwrap().contains("session"));
        assert!(wire.get("activity").is_none());
        assert!(db.get_exports(None).unwrap().is_empty());
        assert_eq!(db.count_activities(None).unwrap(), 0);
    }

    #[test]
    fn retains_original_binding_if_window_closes_during_export() {
        let (_tmp, db, scope) = fixture();
        let binding = bind(&db, &scope);
        let result = job()
            .finish(Some(scope), Some(binding), |_, _| {
                recover(&db).unwrap();
                assert_eq!(db.get_exports(None).unwrap()[0].status, "in_progress");
                assert_eq!(db.count_activities(None).unwrap(), 0);
                db.conn
                    .lock()
                    .execute("UPDATE sessions SET ended_at='now'", [])
                    .unwrap();
                drop(db);
                Ok(success())
            })
            .ok()
            .unwrap();
        let wire = serde_json::to_value(&result).unwrap();
        assert_eq!(wire["manifestSha256"], "a".repeat(64));
        assert_eq!(wire["activity"]["details"]["stream"], "Δstream");
        let db = ProjectDatabase::open(&_tmp.path().join("case.ffxdb")).unwrap();
        let row = &db.get_exports(None).unwrap()[0];
        assert_eq!(row.status, "completed");
        assert_eq!(row.destination, "out/core-export-dir");
        assert_eq!(row.total_files, 3);
        assert_eq!(row.total_bytes, 123);
        assert_eq!(row.manifest_hash, Some("a".repeat(64)));
        assert_eq!(row.source_paths_json, r#"["drive.E01::/p/file"]"#);
        assert_eq!(db.count_activities(Some("export")).unwrap(), 1);
    }

    #[test]
    fn failed_cancelled_and_missing_digest_are_never_verified() {
        for (message, expected) in [
            ("Write failed", "failed"),
            ("Export cancelled", "cancelled"),
            ("Missing manifest digest", "failed"),
        ] {
            let (_tmp, db, scope) = fixture();
            let binding = bind(&db, &scope);
            let result = job().finish(Some(scope), Some(binding), |_, staged| {
                staged(Path::new("out/core-export-dir"))?;
                if message == "Missing manifest digest" {
                    Ok(ExportStatus {
                        manifest_sha256: None,
                        ..success()
                    })
                } else {
                    Err(message.into())
                }
            });
            let wire = serde_json::to_value(result.err().unwrap()).unwrap();
            assert_eq!(wire["reason"], message);
            assert_eq!(wire["activity"]["details"]["status"], expected);
            assert!(wire["activity"]["details"].get("manifestSha256").is_none());
            let row = &db.get_exports(None).unwrap()[0];
            assert_eq!(row.status, expected);
            assert_eq!(row.total_files, 0);
            assert_eq!(row.error.as_deref(), Some(message));
            assert!(row.manifest_hash.is_none());
        }
    }

    #[test]
    fn audit_failure_rolls_back_both_terminal_writes_and_retains_intent() {
        let (_tmp, db, scope) = fixture();
        db.conn.lock().execute_batch("CREATE TRIGGER stop BEFORE INSERT ON activity_log BEGIN SELECT RAISE(ABORT,'fail activity'); END;").unwrap();
        let binding = bind(&db, &scope);
        let reply = job()
            .finish(Some(scope), Some(binding), |_, _| Ok(success()))
            .ok()
            .unwrap();
        assert!(reply.audit.audit_error.is_some());
        assert!(reply.audit.activity.is_none());
        assert_eq!(db.get_exports(None).unwrap()[0].status, "in_progress");
        assert_eq!(db.count_activities(None).unwrap(), 0);
        assert!(reply.status.manifest_sha256.is_some());
        assert!(recover(&db).is_err());
        assert_eq!(db.get_exports(None).unwrap()[0].status, "in_progress");
        db.conn.lock().execute_batch("DROP TRIGGER stop").unwrap();
        recover(&db).unwrap();
        assert_eq!(db.get_exports(None).unwrap()[0].status, "failed");
        assert_eq!(db.count_activities(None).unwrap(), 1);
    }

    #[test]
    fn no_project_does_not_fabricate_a_receipt() {
        let reply = job()
            .run("unbound", None, |_, _| Ok(success()))
            .ok()
            .unwrap();
        assert!(reply.audit.activity.is_none());
        assert!(reply.audit.audit_error.is_none());
        assert!(matches!(
            job().run("unbound", None, |_, _| Err("Write failed".into())),
            Err(Failure::Plain(_))
        ));
    }
}
