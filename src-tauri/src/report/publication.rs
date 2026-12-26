//! Journal the gap between publishing an exclusive output and recording its
//! successful readback. A pending intent never constitutes an issued report.

use super::integrity;
use super::ReportResult;
use crate::commands::project_db::{bounded_report_record, ReportProjectScope};
use crate::project_db::{DbReportRecord, ProjectDatabase};
use parking_lot::Mutex;
use rusqlite::params;
use std::path::Path;

// The project lease excludes other processes. An in-process reopen can still
// reuse that lease and run recovery on a second connection before installation.
static FINALIZING: Mutex<()> = Mutex::new(());
const MARKER: &str = "CORE report publication v1. Expected ";

pub(super) fn publish(
    label: &str,
    output: String,
    scope: Option<ReportProjectScope>,
    intent: Option<DbReportRecord>,
    format: &str,
    render: impl FnOnce(&Path) -> ReportResult<()>,
) -> Result<String, String> {
    let path = Path::new(&output);
    match (scope, intent) {
        (None, None) => integrity::publish(path, render).map_err(|e| e.to_string())?,
        (Some(scope), Some(intent)) => {
            let row = bounded_report_record(intent);
            if row.id.trim().is_empty()
                || row.status != "pending"
                || row.config.is_some()
                || row.format != format
                || row.output_path.as_deref() != Some(output.as_str())
                || !path.is_absolute()
            {
                return Err("Invalid report publication intent".into());
            }
            scope.with_output(
                label,
                || integrity::stage(path, render).map_err(|e| e.to_string()),
                |db, stage| record_publication(db, row, stage.description(), || stage.commit(path)),
            )?;
        }
        _ => return Err("A project report requires both session and history".into()),
    }
    Ok(output)
}

fn record_publication(
    db: &ProjectDatabase,
    mut row: DbReportRecord,
    staged: String,
    commit: impl FnOnce() -> ReportResult<()>,
) -> Result<(), String> {
    let _guard = FINALIZING.lock();
    let intent = format!("{MARKER}{staged}");
    row.error = Some(intent.clone());
    // Autocommit this INSERT separately so an abrupt exit cannot roll it back.
    db.insert_report(&row)
        .map_err(|e| format!("Cannot reserve report history: {e}"))?;
    let outcome = commit();
    let (status, error) = match &outcome {
        Ok(()) => ("completed", None),
        Err(e) => (
            "failed",
            Some(format!(
                "Publication failed. Inspect the destination before reuse. {intent} {e}"
            )),
        ),
    };
    let changed = db
        .conn
        .lock()
        .execute(
            "UPDATE reports SET status=?1, error=?2
         WHERE id=?3 AND status='pending' AND error=?4 AND output_path=?5",
            params![status, error, row.id, intent, row.output_path],
        )
        .map_err(|e| format!("The file may exist. Report history could not be finalized: {e}"))?;
    if changed != 1 {
        return Err("The file may exist. The report publication intent changed.".into());
    }
    outcome.map_err(|e| e.to_string())
}

/// Never read, delete or open a path supplied by a project during recovery.
/// Even identical bytes would not prove that this invocation created the file.
pub(crate) fn recover_pending_reports(db: &ProjectDatabase) -> Result<(), String> {
    let _guard = FINALIZING.lock();
    db.conn.lock().execute(
        "UPDATE reports SET status='failed', error=?1 || error
         WHERE status='pending' AND substr(error,1,length(?2))=?2",
        params!["Publication interrupted. Output unconfirmed. Inspect the destination before reuse. ", MARKER],
    ).map_err(|e| format!("Cannot reconcile interrupted report history: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process};

    const CONTENT: &[u8] = b"synthetic report\n";

    fn row(output: &Path) -> DbReportRecord {
        DbReportRecord {
            id: "synthetic-1".into(),
            title: "Test".into(),
            report_type: "custom".into(),
            format: "html".into(),
            output_path: Some(output.to_str().unwrap().into()),
            generated_at: "2026-01-01T00:00:00Z".into(),
            generated_by: "examiner".into(),
            status: "pending".into(),
            error: None,
            config: None,
        }
    }

    fn stage(output: &Path) -> integrity::StagedReport {
        integrity::stage(output, |path| {
            fs::write(path, CONTENT)?;
            Ok(())
        })
        .unwrap()
    }

    #[test]
    #[ignore = "child process for interrupted_report_publication"]
    fn report_worker() {
        let mode = std::env::var("CORE_TEST_REPORT_CRASH").unwrap();
        let dir = std::env::current_dir().unwrap().canonicalize().unwrap();
        let db = ProjectDatabase::open(&dir.join("case.ffxdb")).unwrap();
        let output = dir.join("report.html");
        let staged = stage(&output);
        record_publication(&db, row(&output), staged.description(), || {
            if mode == "reserved" {
                process::exit(81);
            }
            staged.commit(&output)?;
            if mode == "published" {
                process::exit(82);
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(mode, "recorded");
        process::exit(83);
    }

    #[test]
    fn interrupted_report_publication() {
        use sha2::{Digest, Sha256};
        for (mode, code) in [("reserved", 81), ("published", 82), ("recorded", 83)] {
            let dir = tempfile::tempdir().unwrap();
            let exit = process::Command::new(std::env::current_exe().unwrap())
                .current_dir(dir.path())
                .args([
                    "--exact",
                    "report::publication::tests::report_worker",
                    "--ignored",
                    "--nocapture",
                ])
                .env("CORE_TEST_REPORT_CRASH", mode)
                .status()
                .unwrap();
            assert_eq!(exit.code(), Some(code));
            let output = dir.path().canonicalize().unwrap().join("report.html");
            let database = dir.path().join("case.ffxdb");
            // Inspect the durable state independently, before CORE reopens the WAL.
            let audit = rusqlite::Connection::open_with_flags(
                &database,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .unwrap();
            let (status, destination): (String, String) = audit
                .query_row(
                    "SELECT status,output_path FROM reports WHERE id='synthetic-1'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            drop(audit);
            assert_eq!(Path::new(&destination), output);
            assert_eq!(
                status,
                if mode == "recorded" {
                    "completed"
                } else {
                    "pending"
                }
            );
            if mode == "reserved" {
                assert!(!output.exists());
                // A different writer can claim an unused destination before recovery.
                fs::write(&output, b"unrelated output").unwrap();
            } else {
                assert_eq!(fs::read(&output).unwrap(), CONTENT);
            }
            let original = fs::read(&output).unwrap();
            let db = ProjectDatabase::open(&database).unwrap();
            recover_pending_reports(&db).unwrap();
            recover_pending_reports(&db).unwrap();
            assert_eq!(fs::read(&output).unwrap(), original);
            let records = db.get_reports().unwrap();
            assert_eq!(records.len(), 1);
            let recovered = &records[0];
            if mode == "recorded" {
                assert_eq!(recovered.status, "completed");
                assert_eq!(recovered.error, None);
            } else {
                assert_eq!(recovered.status, "failed");
                let error = recovered.error.as_deref().unwrap();
                assert_eq!(error.matches("Publication interrupted").count(), 1);
                assert!(error.contains(&format!("{:x}", Sha256::digest(CONTENT))));
                if mode == "reserved" {
                    let (_, name) = error.split_once("Temporary filename ").unwrap();
                    assert!(name.starts_with(".core-report-"));
                    assert_eq!(fs::read(dir.path().join(name)).unwrap(), CONTENT);
                }
            }
        }
    }

    #[test]
    fn failure_to_finalize_keeps_an_unconfirmed_intent() {
        let dir = tempfile::tempdir().unwrap();
        let db = ProjectDatabase::open(&dir.path().join("case.ffxdb")).unwrap();
        let output = dir.path().join("report.html");
        let staged = stage(&output);
        db.conn.lock().execute_batch(
            "CREATE TRIGGER refuse_completion BEFORE UPDATE ON reports
             WHEN NEW.status='completed' BEGIN SELECT RAISE(ABORT,'simulated history failure'); END;"
        ).unwrap();
        let result = record_publication(&db, row(&output), staged.description(), || {
            staged.commit(&output)
        });
        assert!(result.unwrap_err().contains("file may exist"));
        assert_eq!(db.get_reports().unwrap()[0].status, "pending");
        recover_pending_reports(&db).unwrap();
        assert_eq!(db.get_reports().unwrap()[0].status, "failed");
        assert_eq!(fs::read(&output).unwrap(), CONTENT);
    }

    #[test]
    fn failed_reservation_and_exclusive_publish_never_claim_success() {
        let dir = tempfile::tempdir().unwrap();
        let db = ProjectDatabase::open(&dir.path().join("case.ffxdb")).unwrap();
        let output = dir.path().join("report.html");
        let staged = stage(&output);
        fs::write(&output, b"existing").unwrap();
        assert!(
            record_publication(&db, row(&output), staged.description(), || staged
                .commit(&output))
            .is_err()
        );
        let mut unrelated = row(&output);
        unrelated.id = "other".into();
        db.insert_report(&unrelated).unwrap();
        assert!(
            record_publication(&db, row(&output), "other".into(), || panic!(
                "Duplicate intent must not publish"
            ))
            .is_err()
        );
        recover_pending_reports(&db).unwrap();
        assert_eq!(fs::read(&output).unwrap(), b"existing");
        let records = db.get_reports().unwrap();
        assert_eq!(records.len(), 2);
        assert!(records
            .iter()
            .any(|r| r.id == "other" && r.status == "pending"));
        assert!(records
            .iter()
            .any(|r| r.id == "synthetic-1" && r.status == "failed"));
    }
}
