//! Save As must move the window to an independent copy of the case database.

use super::{ownership::lock_case, ProjectDatabase, PROJECT_DBS};
use crate::project::{self, FFXProject, ProjectSaveResult};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tracing::warn;

/// Capture before dispatch, since a queued save can otherwise overwrite a
/// project that was closed and opened again in the same window.
pub(crate) struct WindowSave {
    label: String,
    instance: Option<Arc<()>>,
}

impl WindowSave {
    pub(crate) fn capture(label: &str) -> Self {
        let instance = PROJECT_DBS.lock().get(label).map(|db| db.instance.clone());
        Self {
            label: label.into(),
            instance,
        }
    }

    /// The merge wizard has a distinct "merge into open project" flow that
    /// pins the calling window's current case as the first input. Only that
    /// exact, still-open instance may be used as an in-place destination.
    #[cfg(any(feature = "flavor-review", test))]
    pub(crate) fn with_merge_destination<T>(
        &self,
        sources: &[String],
        destination: &str,
        merge: impl FnOnce() -> T,
    ) -> Result<T, String> {
        let manifest = Path::new(destination);
        if sources
            .first()
            .is_some_and(|source| Path::new(source) == manifest)
        {
            let databases = PROJECT_DBS.lock();
            let owned = databases.get(&self.label).is_some_and(|db| {
                self.instance
                    .as_ref()
                    .is_some_and(|id| Arc::ptr_eq(id, &db.instance))
                    && db
                        .window_lock
                        .as_ref()
                        .is_some_and(|(path, _)| path == manifest)
            });
            if !owned || sources.len() < 2 {
                return Err(
                    "In-place merge requires the original project to be open in this window."
                        .into(),
                );
            }
            return Ok(merge());
        }
        let _lock = claim_new_destination(manifest)?;
        Ok(merge())
    }

    pub(crate) fn save(
        &self,
        project: &mut FFXProject,
        path: Option<&str>,
        source: Option<&str>,
    ) -> Result<ProjectSaveResult, String> {
        let destination = path
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| project.default_save_path());
        let manifest = destination.as_path();
        if !manifest
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cffx"))
        {
            return Err("Saving requires a .cffx project filename".into());
        }

        // Hold the same registry lock as DB writes until publication and,
        // for Save As, the window's connection and audit log have switched.
        let mut databases = PROJECT_DBS.lock();
        match (self.instance.as_ref(), databases.get_mut(&self.label)) {
            (Some(instance), Some(active)) if Arc::ptr_eq(instance, &active.instance) => {
                let original = source.map(Path::new).unwrap_or(manifest);
                if active.path() != ProjectDatabase::db_path_for_project(original)
                    || active
                        .window_lock
                        .as_ref()
                        .is_some_and(|(path, _)| path != original)
                {
                    return Err("The original project is not open in this window.".into());
                }
                let id: String = active
                    .conn
                    .lock()
                    .query_row(
                        "SELECT value FROM schema_meta WHERE key='project_id'",
                        [],
                        |row| row.get(0),
                    )
                    .map_err(|e| format!("Cannot confirm the open project identity: {e}"))?;
                if id != project.project_id {
                    return Err("Cannot save another project's data into the open case.".into());
                }
                // The lease excludes other CORE writers. Also refuse a file
                // replaced by a restore or an external editor while open.
                if let Some(expected) = active.manifest_digest {
                    let disk =
                        project::read_project_json_with_limit(original, "original manifest")?;
                    if project::snapshot_digest(disk.as_bytes()) != expected {
                        return Err(
                            "The project file changed on disk. Reopen it before saving.".into()
                        );
                    }
                }
                if original != manifest {
                    return copy_project(&self.label, active, project, manifest);
                }
                Ok(project::save_snapshot(
                    project,
                    path,
                    &mut active.manifest_digest,
                ))
            }
            (None, None) if source.is_none() => {
                let _lock = claim_new_destination(manifest)?;
                Ok(project::save_project(project, path))
            }
            _ => Err("Project changed while saving. Reopen the project and retry.".into()),
        }
    }
}

/// Hold through publication to exclude competing opens and sibling writers.
pub(crate) fn claim_new_destination(manifest: &Path) -> Result<fs::File, String> {
    let lock = lock_case(manifest)?;
    // Never overwrite a different manifest or attach a different case's WAL/index.
    for path in std::iter::once(manifest.to_path_buf()).chain(
        [
            "ffxdb",
            "ffxdb-wal",
            "ffxdb-shm",
            "ffxdb-journal",
            "ffxdb-index",
        ]
        .map(|extension| manifest.with_extension(extension)),
    ) {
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
    Ok(lock)
}

fn copy_project(
    label: &str,
    active: &mut ProjectDatabase,
    project: &mut FFXProject,
    manifest: &Path,
) -> Result<ProjectSaveResult, String> {
    let destination = manifest.to_str().ok_or("Invalid project path")?;
    let lock = claim_new_destination(manifest)?;
    let target = ProjectDatabase::db_path_for_project(manifest);
    active.backup_to(target.to_str().ok_or("Invalid case database path")?)?;

    let result = (|| {
        let mut copy = ProjectDatabase::open(&target)
            .map_err(|e| format!("Cannot open copied case database: {e}"))?;
        project.db_path = target
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        let saved = project::save_snapshot(project, Some(destination), &mut copy.manifest_digest);
        if !saved.success {
            return Err(saved
                .error
                .unwrap_or_else(|| "Cannot save project file".into()));
        }
        copy.window_lock = Some((manifest.to_path_buf(), Arc::new(lock)));
        crate::services::hashing::queue::close_project(label);
        *active = copy;
        Ok(saved)
    })();
    if result.is_ok() {
        crate::logging::set_project_log_dir(label, manifest);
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
    use crate::storage::sessions::with_project_db;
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
        let db =
            ProjectDatabase::open_for_project(&source.with_extension("ffxdb"), &case.project_id)
                .unwrap();
        db.migrate_from_project(&case).unwrap();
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

        let saved = WindowSave::capture(label)
            .save(&mut case, dest.to_str(), source.to_str())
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
        crate::logging::clear_project_log(label);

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
        assert!(WindowSave::capture(label)
            .save(&mut case, Some(dest), Some("different.cffx"))
            .is_err());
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
            assert!(WindowSave::capture(label)
                .save(&mut case, Some(dest), Some(source))
                .is_err());
            assert_eq!(fs::read_to_string(&occupied).unwrap(), "existing");
            assert!(!target.exists());
            fs::remove_file(occupied).unwrap();
        }

        // A directory cannot be replaced with a manifest. The newly copied
        // database must be closed and removed before the user retries.
        fs::create_dir(&target).unwrap();
        assert!(WindowSave::capture(label)
            .save(&mut case, Some(dest), Some(source))
            .is_err());
        assert!(target.is_dir());
        for extension in ["ffxdb", "ffxdb-wal", "ffxdb-shm"] {
            assert!(!target.with_extension(extension).exists());
        }
        let db = PROJECT_DBS.lock().remove(label).unwrap();
        assert_eq!(db.path(), original.with_extension("ffxdb"));
    }
}
