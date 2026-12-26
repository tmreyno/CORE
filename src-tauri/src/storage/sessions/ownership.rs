//! Window ownership of a project and of work queued against an open instance.

use super::{with_project_db, with_project_db_result, ProjectDatabase, PROJECT_DBS};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::Path;
use std::sync::{Arc, LazyLock};

/// Capture this before yielding to a worker. A window label (or even a path)
/// can be reused while an extraction or database operation is queued.
pub(crate) struct ProjectOwner {
    label: String,
    instance: Arc<()>,
}

impl ProjectOwner {
    pub(crate) fn capture(label: &str) -> Result<Self, String> {
        with_project_db(label, |db| {
            Ok(Self {
                label: label.into(),
                instance: Arc::clone(&db.instance),
            })
        })
    }

    pub(crate) fn with<T>(
        &self,
        operation: impl FnOnce(&ProjectDatabase) -> rusqlite::Result<T>,
    ) -> Result<T, String> {
        // Keep the registry locked from the ownership check through the operation.
        with_project_db_result(&self.label, |db| {
            if !Arc::ptr_eq(&db.instance, &self.instance) {
                return Err("The project changed before this operation completed.".into());
            }
            operation(db).map_err(|e| format!("Project DB error: {e}"))
        })
    }
}

// Register before dispatch so destruction can cancel a queued open. Do not hold
// either mutex over SQLite setup, migration or I/O on other project volumes.
static OPENING: LazyLock<Mutex<HashMap<String, Arc<()>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) struct OpeningWindow {
    pub(super) label: String,
    token: Arc<()>,
    previous: Option<Arc<()>>,
}

impl OpeningWindow {
    pub(crate) fn begin(label: &str) -> Result<Self, String> {
        let mut pending = OPENING.lock();
        if pending.contains_key(label) {
            return Err("A project is already opening in this window.".into());
        }
        let token = Arc::new(());
        pending.insert(label.into(), token.clone());
        Ok(Self {
            label: label.into(),
            token,
            previous: PROJECT_DBS.lock().get(label).map(|db| db.instance.clone()),
        })
    }

    fn is_current(&self, pending: &HashMap<String, Arc<()>>) -> bool {
        pending
            .get(&self.label)
            .is_some_and(|token| Arc::ptr_eq(token, &self.token))
    }

    pub(super) fn check(&self) -> Result<(), String> {
        self.is_current(&OPENING.lock())
            .then_some(())
            .ok_or_else(|| "Project open was cancelled.".into())
    }

    /// Reloading this window's own manifest (for example after an explicit
    /// merge) keeps the lease continuously held while rotating the DB instance.
    pub(super) fn lease(&self, manifest: &Path) -> Result<Arc<File>, String> {
        let held = PROJECT_DBS
            .lock()
            .get(&self.label)
            .and_then(|db| db.window_lock.as_ref())
            .filter(|(path, _)| path == manifest)
            .map(|(_, lock)| Arc::clone(lock));
        if let Some(lock) = held {
            validate_case_paths(manifest)?;
            Ok(lock)
        } else {
            lock_case(manifest).map(Arc::new)
        }
    }

    pub(super) fn install(
        &self,
        cffx: &Path,
        db: ProjectDatabase,
    ) -> Result<Option<ProjectDatabase>, String> {
        let mut pending = OPENING.lock();
        if !self.is_current(&pending) {
            return Err("Project open was cancelled.".into());
        }
        let mut databases = PROJECT_DBS.lock();
        match (&self.previous, databases.get(&self.label)) {
            (Some(previous), Some(active)) if Arc::ptr_eq(previous, &active.instance) => {
                crate::services::hashing::queue::close_project(&self.label);
            }
            (None, None) => {}
            _ => return Err("The project changed while opening.".into()),
        }
        let old = databases.insert(self.label.clone(), db);
        crate::logging::set_project_log_dir(&self.label, cffx);
        pending.remove(&self.label);
        Ok(old)
    }

    pub(crate) fn detach(label: &str) -> (Option<ProjectDatabase>, bool) {
        // The same lock order as installation. A new open cannot slip in
        // between cancellation and removing the old window's connection.
        let mut pending = OPENING.lock();
        pending.remove(label);
        let mut databases = PROJECT_DBS.lock();
        crate::services::hashing::queue::close_project(label);
        let db = databases.remove(label);
        if db.is_some() {
            crate::logging::clear_project_log(label);
        }
        let last = db.is_some() && databases.is_empty();
        (db, last)
    }
}

impl Drop for OpeningWindow {
    fn drop(&mut self) {
        let mut pending = OPENING.lock();
        if self.is_current(&pending) {
            pending.remove(&self.label);
        }
    }
}

/// A manifest is replaced atomically on save and SQLite owns the database's
/// file locks. Use a stable sibling for the window lease. Keep the file after
/// close: unlinking it would let another opener lock a different inode.
/// The OS releases the actual lock even on process termination.
pub(crate) fn lock_case(manifest: &Path) -> Result<File, String> {
    let lock = validate_case_paths(manifest)?;
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options
        .open(&lock)
        .map_err(|e| format!("Cannot open project lock {}: {e}", lock.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(
            "This project is already open in another window or process. Close it there first."
                .into(),
        ),
        Err(TryLockError::Error(e)) => {
            Err(format!("Cannot lock project {}: {e}", manifest.display()))
        }
    }
}

#[cfg(windows)]
fn windows_link_count(path: &Path) -> std::io::Result<u32> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };

    let file = File::open(path)?;
    let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // SAFETY: the handle remains open and the output pointer is valid for
    // the duration of the call. Success initializes all information fields.
    unsafe {
        if GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(info.assume_init().nNumberOfLinks)
    }
}

fn validate_case_paths(manifest: &Path) -> Result<std::path::PathBuf, String> {
    if !manifest
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cffx"))
    {
        return Err("Opening a case requires a .cffx project filename.".into());
    }
    let database = ProjectDatabase::db_path_for_project(manifest);
    let lock = database.with_extension("ffxdb-lock");
    for path in [manifest, &database, &lock] {
        match fs::symlink_metadata(path) {
            Ok(meta) => {
                if !meta.is_file() {
                    return Err(format!(
                        "Project files must be regular files: {}",
                        path.display()
                    ));
                }
                #[cfg(unix)]
                let links = std::os::unix::fs::MetadataExt::nlink(&meta);
                #[cfg(windows)]
                let links = windows_link_count(path)
                    .map_err(|e| format!("Cannot inspect {}: {e}", path.display()))?;
                #[cfg(any(unix, windows))]
                if links != 1 {
                    return Err(format!(
                        "Cannot open hard-linked project file: {}",
                        path.display()
                    ));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Cannot inspect {}: {e}", path.display())),
        }
    }
    Ok(lock)
}
