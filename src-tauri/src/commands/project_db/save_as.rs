//! Save As must move the window to an independent copy of the case database.

use super::{ProjectDatabase, PROJECT_DBS};
use crate::project::{self, FFXProject, ProjectSaveResult};
use std::fs;
use std::path::Path;
use tracing::warn;

pub(crate) fn save_project_as(
    label: &str,
    project: &mut FFXProject,
    source: &str,
    destination: &str,
) -> Result<ProjectSaveResult, String> {
    let manifest = Path::new(destination);
    let parent = manifest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !manifest
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cffx"))
    {
        return Err("Save As requires a .cffx project filename".into());
    }
    let target = ProjectDatabase::db_path_for_project(manifest);
    let expected = ProjectDatabase::db_path_for_project(Path::new(source));

    // Use the same lock as all DB writes so none can land in the old case
    // between the snapshot and switching the calling window's connection.
    let mut databases = PROJECT_DBS.lock();
    let active = databases
        .get_mut(label)
        .filter(|db| db.path() == expected)
        .ok_or("The original case database is not open. Reopen the project before Save As.")?;

    // Never attach a different case's WAL or reuse its search index.
    for extension in [
        "ffxdb",
        "ffxdb-wal",
        "ffxdb-shm",
        "ffxdb-journal",
        "ffxdb-index",
    ] {
        let path = manifest.with_extension(extension);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Cannot check {}: {e}", path.display())),
            Ok(_) => {
                return Err(format!(
                    "{} already exists. Choose a different project name.",
                    path.display()
                ))
            }
        }
    }

    // SQLite's online backup includes committed data still in the source WAL.
    // Stage alongside the destination and publish without overwriting a race.
    let staging = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("Cannot stage case database: {e}"))?
        .into_temp_path();
    active
        .conn
        .lock()
        .backup(rusqlite::DatabaseName::Main, &staging, None)
        .map_err(|e| format!("Cannot copy case database: {e}"))?;
    staging
        .persist_noclobber(&target)
        .map_err(|e| format!("Cannot create {}: {e}", target.display()))?;

    let result = (|| {
        let copy = ProjectDatabase::open(&target)
            .map_err(|e| format!("Cannot open copied case database: {e}"))?;
        project.db_path = target
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        let saved = project::save_project(project, Some(destination));
        if !saved.success {
            return Err(saved
                .error
                .unwrap_or_else(|| "Cannot save project file".into()));
        }
        *active = copy;
        Ok(saved)
    })();
    drop(databases);

    if result.is_ok() {
        crate::logging::set_project_log_dir(parent);
    } else if let Err(error) = fs::remove_file(&target) {
        warn!(
            "Could not remove failed Save As database {}: {error}",
            target.display()
        );
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::project_db::with_project_db;
    use tempfile::TempDir;

    fn add_transfer(db: &ProjectDatabase, id: &str) -> rusqlite::Result<()> {
        db.conn.lock().execute(
            "INSERT INTO coc_transfers (id, coc_item_id, timestamp, released_by, received_by, purpose)
             VALUES (?1, 'drive', '2026-01-01', 'examiner', 'custodian', 'storage')",
            [id],
        )?;
        Ok(())
    }

    #[test]
    fn save_as_preserves_uncheckpointed_transfers_and_isolates_future_writes() {
        let dir = TempDir::new().unwrap();
        let source = dir.path().join("original.cffx");
        let dest = dir.path().join("other").join("copy.cffx");
        fs::create_dir(dest.parent().unwrap()).unwrap();
        let mut case = FFXProject::new(dir.path().to_str().unwrap());
        case.db_path = Some("original.ffxdb".into());
        assert!(project::save_project(&case, source.to_str()).success);
        let db = ProjectDatabase::open(&source.with_extension("ffxdb")).unwrap();
        db.conn.lock().execute_batch(
            "PRAGMA wal_autocheckpoint=0;
             INSERT INTO coc_items (id, coc_number, case_number, evidence_id, description, item_type,
                condition, acquisition_date, entered_custody_date, submitted_by, received_by, created_at, modified_at)
             VALUES ('drive', '1', 'case', 'drive', 'USB', 'disk', 'good', '2026-01-01', '2026-01-01',
                'examiner', 'custodian', '2026-01-01', '2026-01-01');"
        ).unwrap();
        db.wal_checkpoint().unwrap();
        add_transfer(&db, "before").unwrap();
        assert!(
            fs::metadata(source.with_extension("ffxdb-wal"))
                .unwrap()
                .len()
                > 0
        );
        let label = "save-as-custody";
        PROJECT_DBS.lock().insert(label.into(), db);

        let saved = save_project_as(
            label,
            &mut case,
            source.to_str().unwrap(),
            dest.to_str().unwrap(),
        )
        .unwrap();
        assert!(saved.success);
        assert_eq!(
            project::load_project(dest.to_str().unwrap())
                .project
                .unwrap()
                .db_path
                .as_deref(),
            Some("copy.ffxdb")
        );
        with_project_db(label, |db| {
            assert_eq!(db.path(), dest.with_extension("ffxdb"));
            add_transfer(db, "after")
        })
        .unwrap();
        PROJECT_DBS.lock().remove(label);
        crate::logging::clear_project_log();

        for (file, expected) in [(&source, vec!["before"]), (&dest, vec!["after", "before"])] {
            let reopened = ProjectDatabase::open(&file.with_extension("ffxdb")).unwrap();
            let mut ids: Vec<_> = reopened
                .get_coc_transfers("drive")
                .unwrap()
                .into_iter()
                .map(|r| r.id)
                .collect();
            ids.sort();
            assert_eq!(ids, expected);
        }
    }

    #[test]
    fn save_as_rejects_unrelated_source_and_destination_and_rolls_back_manifest_failure() {
        let dir = TempDir::new().unwrap();
        let original = dir.path().join("original.cffx");
        let source = original.to_str().unwrap();
        let mut case = FFXProject::new(dir.path().to_str().unwrap());
        let label = "save-as-rollback";
        let db = ProjectDatabase::open(&original.with_extension("ffxdb")).unwrap();
        PROJECT_DBS.lock().insert(label.into(), db);

        let target = dir.path().join("copy.cffx");
        let dest = target.to_str().unwrap();
        assert!(save_project_as(label, &mut case, "different.cffx", dest).is_err());
        assert!(!target.exists());
        assert!(!target.with_extension("ffxdb").exists());

        for extension in [
            "ffxdb",
            "ffxdb-wal",
            "ffxdb-shm",
            "ffxdb-journal",
            "ffxdb-index",
        ] {
            let occupied = target.with_extension(extension);
            fs::write(&occupied, "existing").unwrap();
            assert!(save_project_as(label, &mut case, source, dest).is_err());
            assert_eq!(fs::read_to_string(&occupied).unwrap(), "existing");
            assert!(!target.exists());
            fs::remove_file(occupied).unwrap();
        }

        // A directory cannot be replaced with a manifest. The newly copied
        // database must be closed and removed before the user retries.
        fs::create_dir(&target).unwrap();
        assert!(save_project_as(label, &mut case, source, dest).is_err());
        assert!(target.is_dir());
        for extension in ["ffxdb", "ffxdb-wal", "ffxdb-shm"] {
            assert!(!target.with_extension(extension).exists());
        }
        let db = PROJECT_DBS.lock().remove(label).unwrap();
        assert_eq!(db.path(), original.with_extension("ffxdb"));
    }
}
