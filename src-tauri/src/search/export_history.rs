//! Track the interval between writing a private search export and committing a receipt.
//! Recovery never treats a filename or an expected digest as proof of publication.
use super::{export::ExportReceipt, index_path_from_ffxdb, SearchIndex};
use crate::{commands::project_db::with_project_db_result, project_db::ProjectDatabase};
use parking_lot::Mutex;
use rusqlite::params;
use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, LazyLock},
};

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub project_id: String,
    pub session_id: String,
}

static LIVE: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

pub(crate) struct Attempt {
    id: String,
    label: String,
    scope: Scope,
    instance: Arc<()>,
}

impl Drop for Attempt {
    fn drop(&mut self) {
        LIVE.lock().remove(&self.id);
    }
}

fn db_error(e: rusqlite::Error) -> String {
    format!("Cannot record search export history: {e}")
}

impl Attempt {
    pub(crate) fn capture(label: &str, index: &SearchIndex, scope: Scope) -> Result<Self, String> {
        with_project_db_result(label, |db| {
            let path = index_path_from_ffxdb(db.path().to_str().ok_or("Invalid case path")?);
            if index.index_path != path && index.index_path != path.join("coverage-v1") {
                return Err("The index belongs to a different case".into());
            }
            let id = uuid::Uuid::new_v4().to_string();
            LIVE.lock().insert(id.clone());
            Ok(Self {
                label: label.into(),
                scope,
                id,
                instance: db.instance.clone(),
            })
        })
    }

    fn user(&self, db: &ProjectDatabase) -> Result<String, String> {
        if !Arc::ptr_eq(&self.instance, &db.instance) {
            return Err("The project changed during export".into());
        }
        db.conn
            .lock()
            .query_row(
                "SELECT user FROM sessions WHERE session_id=?1 AND ended_at IS NULL
             AND EXISTS(SELECT 1 FROM schema_meta WHERE key='project_id' AND value=?2)",
                params![self.scope.session_id, self.scope.project_id],
                |row| row.get(0),
            )
            .map_err(|_| "The search export project or examiner session changed".into())
    }

    pub(super) fn start(
        &self,
        destination: &Path,
        stage: &Path,
        header: &serde_json::Value,
    ) -> Result<(), String> {
        with_project_db_result(&self.label, |db| {
            let user = self.user(db)?;
            let details = serde_json::json!({
                "sessionId": self.scope.session_id, "projectId": self.scope.project_id,
                "stagingPath": stage, "snapshot": header["indexSnapshot"],
                "options": header["options"], "expectedHits": header["totalHits"]
            });
            let source: Vec<_> = header["options"]["containerPath"]
                .as_str()
                .into_iter()
                .collect();
            db.conn.lock().execute(
                "INSERT INTO export_history(id,export_type,source_paths_json,destination,started_at,initiated_by,status,options_json)
                 VALUES(?1,'search_jsonl',?2,?3,?4,?5,'in_progress',?6)",
                params![self.id,serde_json::json!(source).to_string(),destination.to_string_lossy(),chrono::Utc::now().to_rfc3339(),user,details.to_string()]
            ).map_err(db_error)?;
            Ok(())
        })
    }

    pub(super) fn publish(
        &self,
        receipt: &ExportReceipt,
        bytes: u64,
        publish: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), String> {
        with_project_db_result(&self.label, |db| {
            self.user(db)?;
            let mut conn = db.conn.lock();
            let tx = conn.transaction().map_err(db_error)?;
            // Reserve the receipt in an uncommitted transaction. A crash on
            // either side of rename will leave only the durable intent.
            let changed = tx
                .execute(
                    "UPDATE export_history SET status='completed', completed_at=?2,
                 total_files=1, total_bytes=?3, manifest_hash=?4 WHERE id=?1
                 AND export_type='search_jsonl' AND status='in_progress' AND destination=?5",
                    params![
                        self.id,
                        chrono::Utc::now().to_rfc3339(),
                        bytes,
                        receipt.sha256,
                        receipt.path.to_string_lossy()
                    ],
                )
                .map_err(db_error)?;
            if changed != 1 {
                return Err("The search export intent changed".into());
            }
            publish()?;
            tx.commit()
                .map_err(|e| format!("Output may exist. Receipt commit failed: {e}"))
        })
    }

    pub(crate) fn fail(&self, error: &str) -> Result<(), String> {
        with_project_db_result(&self.label, |db| {
            if !Arc::ptr_eq(&self.instance, &db.instance) {
                return Err(
                    "Original session closed. Reopen the project to reconcile the attempt.".into(),
                );
            }
            db.conn
                .lock()
                .execute(
                    "UPDATE export_history SET status='failed', error=?2 WHERE id=?1
                 AND export_type='search_jsonl' AND status='in_progress'",
                    params![self.id, error],
                )
                .map_err(db_error)?;
            Ok(())
        })
    }
}

pub(crate) fn recover(db: &ProjectDatabase) -> Result<(), String> {
    let mut conn = db.conn.lock();
    let tx = conn.transaction().map_err(db_error)?;
    let ids = {
        let mut stmt = tx.prepare("SELECT id FROM export_history WHERE export_type='search_jsonl' AND status='in_progress'").map_err(db_error)?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(db_error)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db_error)?
    };
    for id in ids {
        if LIVE.lock().contains(&id) {
            continue;
        }
        tx.execute("UPDATE export_history SET status='failed',manifest_hash=NULL,
                    error='Interrupted search export. Output unconfirmed. Inspect destination before retrying.'
                    WHERE id=?1 AND status='in_progress' AND export_type='search_jsonl'", [id]).map_err(db_error)?;
    }
    tx.commit().map_err(db_error)
}
