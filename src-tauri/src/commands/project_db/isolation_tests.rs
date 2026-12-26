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
    project_db_open_blocking(OpeningWindow::begin(label)?, path.to_str().unwrap().into())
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
fn review_fixture_save_as_keeps_case_history_independent() {
    let fixture = include_bytes!("../../../../tests/fixtures/projects/review-v2.cffx");
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("review.cffx");
    let destination = temp.path().join("handoff").join("copy.cffx");
    fs::create_dir(destination.parent().unwrap()).unwrap();
    fs::write(&source, fixture).unwrap();
    let label = "isolation-review-copy";
    open(label, &source).unwrap();
    let original = ProjectOwner::capture(label).unwrap();
    original
        .with(|db| db.insert_activity(&activity("alice")))
        .unwrap();

    let mut review = crate::project::load_project(source.to_str().unwrap())
        .project
        .unwrap();
    review.name = "Handoff review".into();
    review.touch();
    let result = WindowSave::capture(label)
        .save(&mut review, destination.to_str(), source.to_str())
        .unwrap();
    assert!(result.success, "{:?}", result.error);

    // A queued write from before Save As cannot follow the window to its copy.
    let copy_only = DbActivityEntry {
        id: "second-entry".into(),
        ..activity("bob")
    };
    assert!(original.with(|db| db.insert_activity(&copy_only)).is_err());
    let owner = ProjectOwner::capture(label).unwrap();
    owner.with(|db| db.insert_activity(&copy_only)).unwrap();
    cleanup_window_project_db(label);

    open(label, &destination).unwrap();
    let restored = crate::project::load_project(destination.to_str().unwrap())
        .project
        .unwrap();
    assert_eq!(restored.project_id, "fixture-review-02");
    assert_eq!(restored.name, "Handoff review");
    assert_eq!(restored.db_path.as_deref(), Some("copy.ffxdb"));
    assert_eq!(
        restored.tabs[0].viewer_state["viewerSelection"],
        serde_json::json!([512, 574])
    );
    let searches = with_project_db(label, |db| db.get_saved_searches()).unwrap();
    assert_eq!(searches.len(), 1);
    assert_eq!(searches[0].query, r#""sample text""#);
    assert_eq!(searches[0].query, restored.saved_searches[0].query);
    assert!(searches[0].case_sensitive);
    cleanup_window_project_db(label);

    assert_eq!(fs::read(&source).unwrap(), fixture);
    assert_eq!(audit(&source), ["alice"]);
    assert_eq!(audit(&destination), ["alice", "bob"]);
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
    assert!(project_db_open_blocking(pending, b.to_str().unwrap().into()).is_err());
    assert!(!b.with_extension("ffxdb").exists());
    project_db_open_blocking(next, a.to_str().unwrap().into()).unwrap();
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

#[test]
fn mismatched_database_and_orphan_wal_never_install() {
    let tmp = tempfile::tempdir().unwrap();
    let a = fixture(tmp.path(), "first");
    let b = fixture(tmp.path(), "second");
    let label = "swapped-database";
    open(label, &a).unwrap();
    cleanup_window_project_db(label);
    let db = b.with_extension("ffxdb");
    fs::copy(a.with_extension("ffxdb"), &db).unwrap();
    let bytes = fs::read(&db).unwrap();
    assert!(open(label, &b).unwrap_err().contains("different project"));
    assert_eq!(fs::read(&db).unwrap(), bytes);
    assert!(!sessions::is_open(label));
    fs::remove_file(&db).unwrap();
    let wal = db.with_extension("ffxdb-wal");
    fs::write(&wal, b"preserve").unwrap();
    assert!(open(label, &b).unwrap_err().contains("orphaned"));
    assert_eq!(fs::read(&wal).unwrap(), b"preserve");
    assert!(!db.exists());
    open(label, &a).unwrap();
    let mut wrong = crate::project::load_project(b.to_str().unwrap())
        .project
        .unwrap();
    assert!(WindowSave::capture(label)
        .save(&mut wrong, a.to_str(), None)
        .is_err());
    cleanup_window_project_db(label);
}

#[test]
fn failed_legacy_import_rolls_back_and_retries_as_one_unit() {
    let tmp = tempfile::tempdir().unwrap();
    let path = fixture(tmp.path(), "legacy");
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    value.as_object_mut().unwrap().remove("project_id");
    value["users"] = serde_json::json!([]);
    value["sessions"] = serde_json::json!([
      {"session_id":"s1","user":"one","started_at":"2026-01-01T00:00:00Z","app_version":"1"},
      {"session_id":"s2","user":"two","started_at":"2026-01-01T00:00:01Z","app_version":"1"}
    ]);
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    let identity = crate::project::load_project(path.to_str().unwrap())
        .project
        .unwrap()
        .project_id;
    assert!(identity.starts_with("legacy-"));
    let target = path.with_extension("ffxdb");
    let db = ProjectDatabase::open_for_project(&target, &identity).unwrap();
    db.conn
        .lock()
        .execute_batch(
            "CREATE TRIGGER block_import BEFORE INSERT ON sessions WHEN NEW.session_id='s2'
        BEGIN SELECT RAISE(ABORT,'injected import error'); END;",
        )
        .unwrap();
    drop(db);
    let label = "interrupted-legacy";
    assert!(open(label, &path)
        .unwrap_err()
        .contains("injected import error"));
    assert!(!sessions::is_open(label));
    let c = rusqlite::Connection::open(&target).unwrap();
    for table in ["users", "sessions"] {
        assert_eq!(
            c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r
                .get::<_, u64>(0))
                .unwrap(),
            0
        );
    }
    c.execute_batch("DROP TRIGGER block_import").unwrap();
    drop(c);
    for _ in 0..2 {
        open(label, &path).unwrap();
        assert_eq!(
            with_project_db(label, |db| db.get_sessions())
                .unwrap()
                .len(),
            2
        );
        cleanup_window_project_db(label);
    }
}

#[test]
#[ignore = "child process for interrupted_manifest_publication"]
fn manifest_worker() {
    let path = std::env::current_dir().unwrap().join("case.cffx");
    let point = std::env::var("CORE_TEST_CRASH_SAVE").unwrap();
    assert!(matches!(point.as_str(), "prepared" | "published"));
    open("manifest-worker", &path).unwrap();
    let mut p = crate::project::load_project(path.to_str().unwrap())
        .project
        .unwrap();
    p.name = "new complete snapshot".into();
    WindowSave::capture("manifest-worker")
        .save(&mut p, path.to_str(), None)
        .unwrap();
    panic!("exit point missed");
}

#[test]
fn interrupted_manifest_publication() {
    for point in ["prepared", "published"] {
        let tmp = tempfile::tempdir().unwrap();
        let path = fixture(tmp.path(), "case");
        let old = fs::read(&path).unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .current_dir(tmp.path())
            .args([
                "--exact",
                "commands::project_db::isolation_tests::manifest_worker",
                "--ignored",
            ])
            .env("CORE_TEST_CRASH_SAVE", point)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(77));
        let partials: Vec<_> = fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .filter(|f| f.file_name().to_string_lossy().ends_with(".partial"))
            .collect();
        let label = "manifest-parent";
        open(label, &path).unwrap();
        cleanup_window_project_db(label);
        let p = crate::project::load_project(path.to_str().unwrap())
            .project
            .unwrap();
        if point == "prepared" {
            assert_eq!(old, fs::read(&path).unwrap());
            assert_eq!(partials.len(), 1);
            assert!(partials[0].path().is_file());
            assert_eq!(p.name, "case");
        } else {
            assert!(partials.is_empty());
            assert_eq!(p.name, "new complete snapshot");
        }
    }
}

#[cfg(feature = "flavor-review")]
#[test]
#[ignore = "child process for interrupted_search_publication"]
fn search_worker() {
    use crate::search::{
        self,
        export_history::{Attempt, Scope},
        SearchIndex,
    };
    let point = std::env::var("CORE_TEST_SEARCH_EXIT").unwrap();
    let root = std::env::current_dir().unwrap();
    let path = root.join("case.cffx");
    let db = open("search-worker", &path).unwrap();
    if point == "recover" {
        cleanup_window_project_db("search-worker");
        return;
    }
    assert!(matches!(
        point.as_str(),
        "header" | "prepared" | "published" | "committed"
    ));
    let project_id = crate::project::load_project(path.to_str().unwrap())
        .project
        .unwrap()
        .project_id;
    with_project_db("search-worker",|db|db.conn.lock().execute_batch(
         "INSERT OR IGNORE INTO users(username,first_access,last_access) VALUES ('alice','t','t');
          INSERT OR IGNORE INTO sessions(session_id,user,started_at,app_version) VALUES ('s','alice','2026-01-02T03:04:05Z','1');"
    )).unwrap();
    let index = SearchIndex::open_or_create(&search::index_path_from_ffxdb(&db)).unwrap();
    let query = std::env::var("CORE_TEST_SEARCH_QUERY").unwrap_or_else(|_| "emptyfixture".into());
    let options =
        serde_json::from_value(serde_json::json!({"query":query, "searchContent":false})).unwrap();
    let page = search::query::search(&index, &options).unwrap();
    let attempt = Attempt::capture(
        "search-worker",
        &index,
        Scope {
            project_id,
            session_id: "s".into(),
        },
    )
    .unwrap();
    search::export::export_tracked(
        &index,
        options,
        &root.join("results.jsonl"),
        Some(&page.snapshot),
        Some(&attempt),
    )
    .unwrap();
    panic!("exit point missed");
}

#[cfg(feature = "flavor-review")]
#[test]
fn interrupted_search_publication() {
    use sha2::{Digest, Sha256};
    for point in ["header", "prepared", "published", "committed"] {
        let tmp = tempfile::tempdir().unwrap();
        let path = fixture(tmp.path(), "case");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .current_dir(tmp.path())
            .args([
                "--exact",
                "commands::project_db::isolation_tests::search_worker",
                "--ignored",
                "--nocapture",
            ])
            .env("CORE_TEST_SEARCH_EXIT", point)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(78));
        let dest = tmp.path().join("results.jsonl");
        assert_eq!(dest.exists(), matches!(point, "published" | "committed"));
        for _ in 0..2 {
            let label = "search-reopen";
            open(label, &path).unwrap();
            let (status,hash,metadata):(String,Option<String>,String)=with_project_db(label,|db| db.conn.lock().query_row(
                "SELECT status,manifest_hash,options_json FROM export_history WHERE export_type='search_jsonl'", [],
                |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)))).unwrap();
            cleanup_window_project_db(label);
            let details: serde_json::Value = serde_json::from_str(&metadata).unwrap();
            assert_eq!(
                Path::new(details["stagingPath"].as_str().unwrap()).exists(),
                !dest.exists()
            );
            if point == "committed" {
                assert_eq!(status, "completed");
                assert_eq!(
                    hash.unwrap(),
                    hex::encode(Sha256::digest(fs::read(&dest).unwrap()))
                );
            } else {
                assert_eq!(status, "failed");
                assert!(hash.is_none());
            }
        }
    }
}

#[test]
fn stale_snapshot_before_lease_never_opens_the_database() {
    let tmp = tempfile::tempdir().unwrap();
    let path = fixture(tmp.path(), "stale");
    let project = crate::project::load_project(path.to_str().unwrap())
        .project
        .unwrap();
    for (stamp, token) in [("old", ""), (project.saved_at.as_str(), "changed")] {
        let result = open_checked(
            OpeningWindow::begin("stale").unwrap(),
            path.to_str().unwrap().into(),
            Some(project.project_id.clone()),
            Some(stamp.into()),
            Some(token.into()),
        );
        assert!(result.unwrap_err().contains("changed"));
        assert!(!path.with_extension("ffxdb").exists());
    }
}

#[test]
fn replaced_manifest_cannot_be_overwritten_by_a_delayed_save() {
    let tmp = tempfile::tempdir().unwrap();
    let path = fixture(tmp.path(), "moved");
    let label = "replaced-manifest";
    open(label, &path).unwrap();
    let mut p = crate::project::load_project(path.to_str().unwrap())
        .project
        .unwrap();
    for i in 0..2 {
        p.name = format!("legitimate update {i}");
        assert!(
            WindowSave::capture(label)
                .save(&mut p, path.to_str(), None)
                .unwrap()
                .success
        );
    }
    let mut changed = p.clone();
    changed.name = "external revision".into();
    assert!(crate::project::save_project(&changed, path.to_str()).success);
    let expected = fs::read(&path).unwrap();
    assert!(WindowSave::capture(label)
        .save(&mut p, path.to_str(), None)
        .unwrap_err()
        .contains("changed on disk"));
    assert_eq!(fs::read(&path).unwrap(), expected);
    cleanup_window_project_db(label);
}

#[test]
fn merge_binds_the_output_and_rejects_swapped_input_before_publication() {
    let temp = tempfile::tempdir().unwrap();
    let first = fixture(temp.path(), "source-a");
    let second = fixture(temp.path(), "source-b");
    let label = "merge-database-check";
    open(label, &first).unwrap();
    cleanup_window_project_db(label);
    let paths = vec![
        first.to_str().unwrap().to_owned(),
        second.to_str().unwrap().to_owned(),
    ];
    let merge = |output: &Path| {
        crate::project::merge::execute_merge(
            &paths,
            output.to_str().unwrap(),
            "merged",
            None,
            None,
            None,
        )
    };
    let good = temp.path().join("paired.cffx");
    let result = merge(&good);
    assert!(result.success, "{:?}", result.error);
    let db = rusqlite::Connection::open(good.with_extension("ffxdb")).unwrap();
    let id: String = db
        .query_row(
            "SELECT value FROM schema_meta WHERE key='project_id'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        id,
        crate::project::load_project(good.to_str().unwrap())
            .project
            .unwrap()
            .project_id
    );
    drop(db);
    fs::copy(
        first.with_extension("ffxdb"),
        second.with_extension("ffxdb"),
    )
    .unwrap();
    let bad = temp.path().join("swapped.cffx");
    let result = merge(&bad);
    assert!(!result.success && result.error.unwrap().contains("identity"));
    assert!(!bad.exists() && !bad.with_extension("ffxdb").exists());
}
