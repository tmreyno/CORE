//! Exercise the first path lookup in a fresh process, before deferred setup.
use ffx_check_lib::{app_paths, commands::portable};
use std::{env, fs, process::Command};

#[test]
fn marker_controls_database_and_audit_paths_before_deferred_setup() {
    const CHILD: &str = "CORE_TEST_PORTABLE_FIRST_ACCESS";
    let exe = env::current_exe().unwrap();
    if env::var_os(CHILD).is_some() {
        let data = exe.parent().unwrap().join("CoreAcquireData");
        let database = app_paths::global_db_path();
        assert_eq!(database, data.join("config/ffx.db"));
        assert_eq!(app_paths::global_audit_log_dir(), data.join("logs"));
        assert!(portable::is_portable());
        portable::init_portable_mode();
        assert_eq!(app_paths::global_db_path(), database);
        assert!(database.parent().unwrap().is_dir());
        return;
    }

    // The marker is scoped to the copy. Other test binaries never see it.
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join(exe.file_name().unwrap());
    fs::copy(&exe, &copy).unwrap();
    fs::write(dir.path().join("portable.marker"), []).unwrap();
    let result = Command::new(copy)
        .env(CHILD, "1")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}
