//! Disposable SQLite fixtures for native window, examiner and recovery boundaries.
use super::*;
use crate::project::FFXProject;
use crate::project_db::{DbActivityEntry, DbProjectSession};
use crate::storage::sessions::{lock_case, WindowSave};
use std::fs;
use std::path::{Path, PathBuf};

fn fixture(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name).with_extension("cffx");
    let mut project = FFXProject::new(dir.to_str().unwrap());
    project.name = name.to_string();
    assert!(
        WindowSave::capture("fixture-only")
            .save(&mut project, path.to_str(), None)
            .unwrap()
            .success
    );
    path
}

fn open(label: &str, path: &Path) -> Result<String, String> {
    sessions::open(OpeningWindow::begin(label)?, path.to_str().unwrap().into())
}

fn activity(user: &str) -> DbActivityEntry {
    DbActivityEntry {
        id: "same-id-in-each-project".into(),
        timestamp: "2026-01-02T03:04:05Z".into(),
        user: user.into(),
        category: "system".into(),
        action: "session_start".into(),
        description: format!("Opened by {user}"),
        file_path: None,
        details: None,
    }
}

/// Read through a separate SQLite connection, bypassing CORE and its registry.
fn audit(path: &Path) -> Vec<String> {
    let db = rusqlite::Connection::open_with_flags(
        path.with_extension("ffxdb"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let integrity: String = db
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(integrity, "ok");
    let mut sql = db
        .prepare("SELECT user FROM activity_log ORDER BY id")
        .unwrap();
    sql.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
}

#[test]
fn independent_windows_reject_duplicate_opens_saves_and_late_work() {
    let temp = tempfile::tempdir().unwrap();
    let a = fixture(temp.path(), "a");
    let b = fixture(temp.path(), "b");
    let (left, right) = ("isolation-left", "isolation-right");
    open(left, &a).unwrap();
    open(right, &b).unwrap();
    let original = ProjectOwner::capture(left).unwrap();
    let peer = ProjectOwner::capture(right).unwrap();
    let queued_save = WindowSave::capture(left);
    let manifest = fs::read(&a).unwrap();
    let mut other = FFXProject::new(".");
    assert!(open(right, &a).unwrap_err().contains("already open"));
    assert!(WindowSave::capture("isolation-first-save")
        .save(&mut other, a.to_str(), None)
        .is_err());
    assert!(WindowSave::capture(right)
        .save(&mut other, a.to_str(), None)
        .is_err());
    assert!(WindowSave::capture(right)
        .save(&mut other, a.to_str(), b.to_str())
        .is_err());
    original
        .with(|db| db.insert_activity(&activity("alice")))
        .unwrap();
    peer.with(|db| db.insert_activity(&activity("bob")))
        .unwrap();

    // A worker already dispatched when the window closed cannot use its
    // replacement even when both the new label and file path are identical.
    cleanup_window_project_db(left);
    open(left, &a).unwrap();
    assert!(original.with(|db| db.count_activities(None)).is_err());
    assert!(queued_save.save(&mut other, a.to_str(), None).is_err());
    assert_eq!(fs::read(&a).unwrap(), manifest);
    let reopened = ProjectOwner::capture(left).unwrap();
    let c = fixture(temp.path(), "c");
    open(left, &c).unwrap();
    assert!(reopened
        .with(|db| db.insert_activity(&activity("stale")))
        .is_err());
    cleanup_window_project_db(left);
    assert_eq!(peer.with(|db| db.count_activities(None)).unwrap(), 1);
    cleanup_window_project_db(right);
    assert_eq!(audit(&a), ["alice"]);
    assert_eq!(audit(&b), ["bob"]);
    assert!(audit(&c).is_empty());
}

#[test]
fn destroyed_window_cannot_be_resurrected_by_queued_open_or_close() {
    let temp = tempfile::tempdir().unwrap();
    let a = fixture(temp.path(), "first");
    let b = fixture(temp.path(), "next");
    let label = "isolation-destroy";
    let pending = OpeningWindow::begin(label).unwrap();
    assert!(OpeningWindow::begin(label).is_err());
    cleanup_window_project_db(label);
    let next = OpeningWindow::begin(label).unwrap();
    assert!(sessions::open(pending, b.to_str().unwrap().into()).is_err());
    assert!(!b.with_extension("ffxdb").exists());
    sessions::open(next, a.to_str().unwrap().into()).unwrap();
    let closing = take_window_project(label);
    open(label, &b).unwrap();
    project_db_close_blocking(label.into(), closing).unwrap();
    with_project_db(label, |db| db.insert_activity(&activity("new"))).unwrap();
    cleanup_window_project_db(label);
    assert!(audit(&a).is_empty());
    assert_eq!(audit(&b), ["new"]);
}

#[cfg(unix)]
#[test]
fn directory_and_file_aliases_cannot_bypass_project_lock() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let a = fixture(temp.path(), "a");
    let alias = temp.path().join("alias");
    symlink(temp.path(), &alias).unwrap();
    open("isolation-alias", &a).unwrap();
    assert!(open("isolation-second", &alias.join("a.cffx"))
        .unwrap_err()
        .contains("already open"));
    let linked = temp.path().join("linked.cffx");
    symlink(&a, &linked).unwrap();
    assert!(open("isolation-second", &linked).is_err());
    assert!(!linked.with_extension("ffxdb").exists());
    let b = fixture(temp.path(), "b");
    fs::hard_link(a.with_extension("ffxdb"), b.with_extension("ffxdb")).unwrap();
    assert!(open("isolation-second", &b).is_err());
    fs::remove_file(b.with_extension("ffxdb")).unwrap();
    cleanup_window_project_db("isolation-alias");
}

#[test]
fn examiner_identity_and_first_committed_closure_survive_stale_writes() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sessions.ffxdb");
    let db = ProjectDatabase::open(&path).unwrap();
    db.conn.lock().execute_batch("INSERT INTO users(username,first_access,last_access) VALUES ('alice','a','a'),('bob','b','b');").unwrap();
    let session = DbProjectSession {
        session_id: "session".into(),
        user: "alice".into(),
        started_at: "2025-01-02T03:04:05Z".into(),
        ended_at: None,
        duration_seconds: None,
        hostname: Some("desk".into()),
        app_version: "1".into(),
        summary: None,
    };
    db.upsert_session(&session).unwrap();
    let mut collision = session.clone();
    collision.user = "bob".into();
    collision.summary = Some("another examiner".into());
    assert!(db.upsert_session(&collision).is_err());
    collision.user = "alice".into();
    collision.hostname = Some("another desk".into());
    assert!(db.upsert_session(&collision).is_err());
    db.end_session("session", Some("original")).unwrap();
    let closed = db.get_sessions().unwrap().pop().unwrap();
    assert!(closed.ended_at.is_some());
    db.upsert_session(&closed).unwrap();
    assert!(db.upsert_session(&session).is_err());
    db.end_session("session", Some("stale")).unwrap();
    drop(db);
    let reopened = ProjectDatabase::open(&path).unwrap();
    let row = reopened.get_sessions().unwrap().pop().unwrap();
    assert_eq!(row.ended_at, closed.ended_at);
    assert_eq!(row.duration_seconds, closed.duration_seconds);
    assert_eq!(row.user, "alice");
    assert_eq!(row.summary.as_deref(), Some("original"));
}

#[test]
#[ignore = "subprocess for process_lock_and_crash_recovery"]
fn case_worker() {
    let mode = std::env::var("CORE_TEST_CASE_WORKER").unwrap();
    let path = std::env::current_dir().unwrap().join("case.cffx");
    let result = open("worker", &path);
    if mode == "contend" {
        assert!(result.unwrap_err().contains("already open"));
        std::process::exit(73);
    }
    assert_eq!(mode, "crash");
    result.unwrap();
    with_project_db("worker", |db| {
        db.conn.lock().execute_batch("PRAGMA wal_autocheckpoint=0;
            INSERT INTO users(username,first_access,last_access) VALUES ('alice','a','a');
            INSERT INTO sessions(session_id,user,started_at,app_version) VALUES ('s','alice','2026-01-02T03:04:05Z','1');")?;
        db.insert_activity(&activity("alice"))?;
        db.conn.lock().execute_batch("BEGIN IMMEDIATE; UPDATE activity_log SET user='uncommitted';")
    }).unwrap();
    // Skip normal application cleanup and all SQLite, file and lock destructors.
    std::process::exit(74);
}

#[test]
fn process_lock_and_crash_recovery() {
    let temp = tempfile::tempdir().unwrap();
    let path = fixture(temp.path(), "case");
    let worker = |mode, expected| {
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .current_dir(temp.path())
            .args([
                "--exact",
                "commands::project_db::isolation_tests::case_worker",
                "--ignored",
                "--nocapture",
            ])
            .env("CORE_TEST_CASE_WORKER", mode)
            .status()
            .unwrap();
        assert_eq!(result.code(), Some(expected));
    };
    open("isolation-crash", &path).unwrap();
    worker("contend", 73);
    cleanup_window_project_db("isolation-crash");
    worker("crash", 74);
    assert!(
        fs::metadata(path.with_extension("ffxdb-wal"))
            .unwrap()
            .len()
            > 0
    );
    open("isolation-crash", &path).unwrap();
    let sessions = with_project_db("isolation-crash", |db| db.get_sessions()).unwrap();
    assert_eq!(sessions.len(), 1);
    assert!(sessions[0].ended_at.is_none() && sessions[0].duration_seconds.is_none());
    cleanup_window_project_db("isolation-crash");
    assert_eq!(audit(&path), ["alice"]);
}

#[test]
fn backup_never_overwrites_another_case_or_reuses_its_sidecars() {
    let temp = tempfile::tempdir().unwrap();
    let a = fixture(temp.path(), "original");
    let b = fixture(temp.path(), "unrelated");
    let left = "backup-original";
    let right = "backup-unrelated";
    open(left, &a).unwrap();
    open(right, &b).unwrap();
    with_project_db(left, |db| db.insert_activity(&activity("a"))).unwrap();
    with_project_db(right, |db| db.insert_activity(&activity("b"))).unwrap();
    let backup = |path: &Path| utilities::backup_case(left, path.to_str().unwrap());
    assert!(backup(&b.with_extension("ffxdb")).is_err());
    assert!(backup(&b).is_err());
    cleanup_window_project_db(right);
    assert!(backup(&b.with_extension("ffxdb")).is_err());
    assert!(backup(&b.with_extension("ffxdb-wal")).is_err());
    assert_eq!(audit(&b), ["b"]);
    let snapshot = temp.path().join("snapshot.ffxdb");
    let wal = snapshot.with_extension("ffxdb-wal");
    fs::write(&wal, b"existing").unwrap();
    assert!(backup(&snapshot).is_err());
    assert!(!snapshot.exists());
    assert_eq!(fs::read(&wal).unwrap(), b"existing");
    fs::remove_file(wal).unwrap();
    backup(&snapshot).unwrap();
    assert!(backup(&snapshot).is_err());
    assert_eq!(audit(&snapshot), ["a"]);
    let occupied = temp.path().join("occupied.db");
    fs::write(&occupied, b"untouched").unwrap();
    assert!(backup(&occupied).is_err());
    assert_eq!(fs::read(&occupied).unwrap(), b"untouched");
    cleanup_window_project_db(left);
}

#[test]
fn merge_can_target_new_output_or_its_own_pinned_open_case_only() {
    let dir = tempfile::tempdir().unwrap();
    let a = fixture(dir.path(), "merge-a");
    let b = fixture(dir.path(), "merge-b");
    let dest = dir.path().join("combined.cffx");
    let first = a.to_str().unwrap();
    let second = b.to_str().unwrap();
    let inputs = vec![first.to_owned(), second.to_owned()];
    let window = "isolation-merge-owner";
    let peer = "isolation-merge-peer";
    open(window, &a).unwrap();
    open(peer, &b).unwrap();
    let own = WindowSave::capture(window);
    assert!(WindowSave::capture(peer)
        .with_merge_destination(&inputs, first, || panic!("foreign project"))
        .is_err());
    assert!(own
        .with_merge_destination(&inputs, second, || panic!("non-pinned input"))
        .is_err());
    own.with_merge_destination(&inputs, first, || ()).unwrap();
    own.with_merge_destination(&inputs, dest.to_str().unwrap(), || {
        assert!(lock_case(&dest).is_err());
    })
    .unwrap();
    open(window, &a).unwrap();
    assert!(own
        .with_merge_destination(&inputs, first, || panic!("stale merge"))
        .is_err());
    assert!(open(peer, &a).unwrap_err().contains("already open"));
    cleanup_window_project_db(window);
    cleanup_window_project_db(peer);
    assert!(WindowSave::capture(window)
        .with_merge_destination(&inputs, first, || panic!("closed"))
        .is_err());
}
