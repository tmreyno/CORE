//! Bind a native NTFS export to the initiating project before any output is
//! written. Record both terminal rows before returning the result to WebKit.
use crate::common::vfs::export::ExportStatus;
use crate::project::ActivityLogEntry;
use crate::project_db::ProjectDatabase;
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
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

pub(super) struct Attempt {
    pub id: String,
    pub container: String,
    pub root: String,
    pub parent: PathBuf,
    pub stream: Option<String>,
    pub started: String,
}

// Do not hold a transaction or the window registry lock during the export.
// This existing-file connection stays bound even if a window changes projects.
fn bind(db: &ProjectDatabase, scope: &Scope) -> Result<Connection, String> {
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
    Ok(conn)
}

#[derive(Deserialize)]
struct Identity {
    project_id: String,
}

fn confirm_project(scope: &Scope) -> Result<(), String> {
    let text = crate::project::read_project_json_with_limit(&scope.project_path, "export project")?;
    let id: Identity = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if id.project_id != scope.project_id {
        return Err("The export project identifier changed".into());
    }
    Ok(())
}

impl Attempt {
    pub(super) fn run(
        self,
        label: &str,
        scope: Option<Scope>,
        worker: impl FnOnce(&Self, &mut Option<PathBuf>) -> Result<ExportStatus, String>,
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
        log: Option<Result<Connection, String>>,
        worker: impl FnOnce(&Self, &mut Option<PathBuf>) -> Result<ExportStatus, String>,
    ) -> Result<Confirmed, Failure> {
        // A supplied project must still be the one that initiated the export.
        // Stop before opening evidence or creating files if the binding failed.
        // A later write failure is different: preserve the worker's real outcome.
        let log = log.transpose().map_err(|error| Failure::Recorded {
            reason: "Export not started. Reopen the original project and select the source again."
                .into(),
            audit: Box::new(Receipt {
                activity: None,
                audit_error: Some(error),
            }),
        })?;
        let mut partial = None;
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| worker(&self, &mut partial)))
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
            (Some(scope), Some(mut conn)) => {
                match self.record(&mut conn, &scope, &result, partial.as_deref()) {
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
        conn: &mut Connection,
        scope: &Scope,
        result: &Result<ExportStatus, String>,
        partial: Option<&Path>,
    ) -> rusqlite::Result<ActivityLogEntry> {
        let ended = chrono::Utc::now().to_rfc3339();
        let (status, output, entries, streams, bytes, digest, error) = match result {
            Ok(s) => (
                "completed",
                s.directory.as_path(),
                s.entries,
                s.streams,
                s.bytes,
                s.manifest_sha256.as_deref(),
                None,
            ),
            Err(e) => (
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
        };
        let target = format!("{}::{}", self.container, self.root);
        let destination = output.to_string_lossy();
        let mut details = json!({
            "operationId":self.id, "sessionId":scope.session_id, "projectId":scope.project_id,
            "containerPath":self.container, "entryPath":self.root, "stream":self.stream,
            "requestedDestination":self.parent, "destination":destination, "status":status,
            "entries":entries,"streams":streams,"bytes":bytes,
        });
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
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO export_history (id,export_type,source_paths_json,destination,started_at,completed_at,initiated_by,status,total_files,total_bytes,encrypted,manifest_hash,error,options_json)
             VALUES (?1,'ntfs',?2,?3,?4,?5,?6,?7,?8,?9,0,?10,?11,?12)",
            params![self.id,json!([target]).to_string(),destination.as_ref(),self.started,ended,scope.user,status,streams,bytes,digest,error,options],
        )?;
        tx.execute(
            "INSERT INTO activity_log (id,timestamp,user,category,action,description,file_path,details)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![entry.id,entry.timestamp,entry.user,entry.category,entry.action,entry.description,target,options],
        )?;
        tx.commit()?;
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
        std::fs::write(&scope.project_path, r#"{"project_id":"case"}"#).unwrap();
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
                *staged = Some("out/core-export-dir".into());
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
    fn audit_failure_rolls_back_both_rows_without_relabelling_verified_output() {
        let (_tmp, db, scope) = fixture();
        db.conn.lock().execute_batch("CREATE TRIGGER stop BEFORE INSERT ON activity_log BEGIN SELECT RAISE(ABORT,'fail activity'); END;").unwrap();
        let binding = bind(&db, &scope);
        let reply = job()
            .finish(Some(scope), Some(binding), |_, _| Ok(success()))
            .ok()
            .unwrap();
        assert!(reply.audit.audit_error.is_some());
        assert!(reply.audit.activity.is_none());
        assert!(db.get_exports(None).unwrap().is_empty());
        assert_eq!(db.count_activities(None).unwrap(), 0);
        assert!(reply.status.manifest_sha256.is_some());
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
