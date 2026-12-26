// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

mod browser;

use super::{artifact_extension_matches, truncate_metadata_value};
use crate::commands::hash::HashSourceInput;
use crate::common::NormalizedArtifact;
use crate::viewer::document::database_viewer::{database_info, DatabaseSnapshot};
use std::collections::BTreeMap;

const SQLITE_METADATA_NAME_LIMIT: usize = 12;

pub(super) async fn enrich_sqlite_artifact_metadata(
    source: &HashSourceInput,
    artifact: &mut NormalizedArtifact,
) -> Result<(), String> {
    if !is_sqlite_artifact(artifact) {
        return Ok(());
    }

    let source = source.clone();
    let expected_id = artifact.source_id.clone();
    let expected_size = artifact.size;
    let metadata_result = tauri::async_runtime::spawn_blocking(move || {
        let snapshot = DatabaseSnapshot::from_input(&source).map_err(|e| e.to_string())?;
        if snapshot.source_id != expected_id || snapshot.size != expected_size {
            return Err("SQLite source identity or size changed after extraction".to_string());
        }
        sqlite_artifact_metadata(snapshot)
    })
    .await
    .map_err(|e| format!("SQLite artifact metadata task failed: {e}"))?;

    match metadata_result {
        Ok(metadata) => {
            artifact.metadata.extend(metadata);
        }
        Err(error) => {
            artifact
                .metadata
                .insert("sqlite.schemaStatus".to_string(), "unavailable".to_string());
            artifact.metadata.insert(
                "sqlite.schemaError".to_string(),
                truncate_metadata_value(&error, 180),
            );
        }
    }

    Ok(())
}

pub(super) fn is_sqlite_artifact(artifact: &NormalizedArtifact) -> bool {
    artifact.category == "database"
        || artifact.metadata.contains_key("sqlite.pageSize")
        || matches!(
            artifact.name.to_ascii_lowercase().as_str(),
            "history" | "cookies" | "web data"
        )
        || artifact.mime_type.as_deref() == Some("application/x-sqlite3")
        || artifact_extension_matches(artifact, &["db", "sqlite", "sqlite3", "sqlitedb"])
}

#[cfg(test)]
pub(super) fn sqlite_artifact_metadata_from_source(
    source: &HashSourceInput,
) -> Result<BTreeMap<String, String>, String> {
    sqlite_artifact_metadata(DatabaseSnapshot::from_input(source).map_err(|e| e.to_string())?)
}

fn sqlite_artifact_metadata(
    snapshot: DatabaseSnapshot,
) -> Result<BTreeMap<String, String>, String> {
    let info = database_info(&snapshot).map_err(|e| e.to_string())?;
    let mut metadata = BTreeMap::new();
    metadata.insert("sqlite.schemaStatus".into(), "read".into());
    metadata.insert("sqlite.quickCheck".into(), "ok".into());
    metadata.insert("sqlite.pageCount".into(), info.page_count.to_string());
    metadata.insert("sqlite.sourceSha256".into(), snapshot.sha256);
    metadata.insert("sqlite.walStatus".into(), snapshot.wal_status);
    if let Some(digest) = snapshot.journal_sha256 {
        metadata.insert("sqlite.rollbackJournalSha256".into(), digest);
        metadata.insert(
            "sqlite.rollbackJournal".into(),
            "inactive header, no replay".into(),
        );
    }
    if let Some(digest) = snapshot.wal_sha256 {
        metadata.insert("sqlite.walSha256".into(), digest);
    }
    metadata.insert(
        "sqlite.recordScope".into(),
        "Live rows at last visible commit. Deleted records were not recovered.".into(),
    );
    browser::summarize(&snapshot.conn, &mut metadata)?;

    let user_tables: Vec<_> = info
        .tables
        .iter()
        .filter(|table| !table.is_system)
        .collect();
    let system_tables: Vec<_> = info.tables.iter().filter(|table| table.is_system).collect();
    let total_rows = sqlite_total_rows(&info.tables);

    metadata.insert(
        "sqlite.tableCount".to_string(),
        info.tables.len().to_string(),
    );
    metadata.insert("sqlite.viewCount".to_string(), info.views.len().to_string());
    metadata.insert(
        "sqlite.userTableCount".to_string(),
        user_tables.len().to_string(),
    );
    metadata.insert(
        "sqlite.systemTableCount".to_string(),
        system_tables.len().to_string(),
    );
    metadata.insert("sqlite.totalRows".to_string(), total_rows.to_string());
    metadata.insert("sqlite.journalMode".to_string(), info.journal_mode);
    metadata.insert("sqlite.sqliteVersion".to_string(), info.sqlite_version);

    if !info.tables.is_empty() {
        metadata.insert(
            "sqlite.tableNames".to_string(),
            limited_names(info.tables.iter().map(|table| table.name.as_str())),
        );
        metadata.insert("sqlite.tables".to_string(), table_summaries(&info.tables));
    }
    if !info.views.is_empty() {
        metadata.insert(
            "sqlite.viewNames".to_string(),
            limited_names(info.views.iter().map(String::as_str)),
        );
    }
    if let Some(largest) = info.tables.iter().max_by_key(|table| table.row_count) {
        metadata.insert(
            "sqlite.largestTable".to_string(),
            format!("{} ({} rows)", largest.name, largest.row_count),
        );
    }

    Ok(metadata)
}

fn table_summaries(tables: &[crate::viewer::document::database_viewer::TableSummary]) -> String {
    let mut values: Vec<String> = tables
        .iter()
        .take(SQLITE_METADATA_NAME_LIMIT)
        .map(|table| {
            format!(
                "{} ({} rows, {} cols)",
                table.name, table.row_count, table.column_count
            )
        })
        .collect();
    if tables.len() > SQLITE_METADATA_NAME_LIMIT {
        values.push(format!(
            "{} more table(s)",
            tables.len() - SQLITE_METADATA_NAME_LIMIT
        ));
    }
    values.join(", ")
}

pub(super) fn sqlite_total_rows(
    tables: &[crate::viewer::document::database_viewer::TableSummary],
) -> i64 {
    tables.iter().fold(0i64, |total, table| {
        total.saturating_add(table.row_count.max(0))
    })
}

fn limited_names<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let values: Vec<&str> = names.take(SQLITE_METADATA_NAME_LIMIT).collect();
    values.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewer::document::database_viewer::{get_database_info, query_table_rows};
    use rusqlite::Connection;
    use std::{fs, path::Path};

    fn metadata(path: &Path) -> Result<BTreeMap<String, String>, String> {
        let input = serde_json::from_value(serde_json::json!({"path":path})).unwrap();
        sqlite_artifact_metadata_from_source(&input)
    }

    #[test]
    fn committed_wal_replaces_deleted_rows_without_touching_sidecars() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("history #1.sqlite");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
            CREATE TABLE urls(id INTEGER PRIMARY KEY,url TEXT);
            CREATE TABLE visits(id INTEGER PRIMARY KEY,url INTEGER,visit_time INTEGER);
            INSERT INTO urls VALUES(10,'https://example.test/a');
            INSERT INTO visits VALUES(1,10,11644473600000001);
            PRAGMA wal_checkpoint(TRUNCATE);
            BEGIN;
            DELETE FROM visits WHERE id=1;
            INSERT INTO visits VALUES(2,10,11644473600000002),(3,11,0);
            COMMIT;
            BEGIN;
            DELETE FROM visits;",
        )
        .unwrap();
        // A live writer holds mandatory byte-range locks in -shm on Windows.
        // Exercise the live database, then compare every byte of a detached
        // evidence set, including a stale SHM that must never be reused.
        let live = metadata(&path).unwrap();
        let evidence = tempfile::tempdir().unwrap();
        for name in ["history #1.sqlite", "history #1.sqlite-wal"] {
            fs::copy(tmp.path().join(name), evidence.path().join(name)).unwrap();
        }
        fs::write(evidence.path().join("history #1.sqlite-shm"), b"stale").unwrap();
        let path = evidence.path().join("history #1.sqlite");
        let source_state = || {
            let mut files = fs::read_dir(evidence.path())
                .unwrap()
                .map(|entry| {
                    let p = entry.unwrap().path();
                    (p.clone(), fs::read(p).unwrap())
                })
                .collect::<Vec<_>>();
            files.sort();
            files
        };
        let before = source_state();
        let m = metadata(&path).unwrap();
        assert_eq!(m, live);
        assert_eq!(m["browser.chromium.visits.count"], "2");
        assert_eq!(
            m["browser.chromium.visits.firstUtc"],
            "1970-01-01T00:00:00.000002Z"
        );
        assert_eq!(m["browser.chromium.visits.unavailableTimes"], "1");
        assert_eq!(m["browser.chromium.visits.missingTargets"], "1");
        assert_eq!(m["browser.chromium.visits.status"], "partial");
        assert!(m.contains_key("sqlite.walSha256"));
        assert!(m["sqlite.recordScope"].contains("Deleted records were not recovered"));
        let visible = query_table_rows(&path, "visits", 0, 10).unwrap();
        assert_eq!(visible.total_count, 2);
        assert_eq!(visible.rows[0][0], "2");
        assert_eq!(visible.rows[1][0], "3");
        assert_eq!(source_state(), before);
    }

    #[test]
    fn damaged_wal_and_rollback_journal_prevent_clean_schema() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("source");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=WAL; CREATE TABLE users(id);INSERT INTO users VALUES(1);",
        )
        .unwrap();
        let copy = tmp.path().join("copy");
        let wal = tmp.path().join("copy-wal");
        fs::copy(&path, &copy).unwrap();
        let mut bytes = fs::read(tmp.path().join("source-wal")).unwrap();
        fs::write(&wal, &bytes[..bytes.len() - 1]).unwrap();
        assert!(metadata(&copy)
            .unwrap_err()
            .contains("Truncated active WAL frame"));
        bytes[72] ^= 1;
        fs::write(&wal, &bytes).unwrap();
        assert!(metadata(&copy)
            .unwrap_err()
            .contains("WAL frame checksum mismatch"));
        bytes[28] ^= 1;
        fs::write(&wal, &bytes).unwrap();
        assert!(metadata(&copy)
            .unwrap_err()
            .contains("WAL header checksum mismatch"));
        fs::remove_file(wal).unwrap();
        fs::write(tmp.path().join("copy-journal"), b"incomplete").unwrap();
        assert!(metadata(&copy).unwrap_err().contains("rollback journal"));
    }

    #[test]
    fn browser_times_and_cookie_summary_preserve_precision_and_exclude_payloads() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let db = Connection::open(tmp.path()).unwrap();
        db.execute_batch("CREATE TABLE moz_cookies(id INTEGER, creationTime INTEGER, host TEXT,name TEXT,value TEXT);
           INSERT INTO moz_cookies VALUES(1,-1,'example.test','id','SENSITIVE_CONTROL'),(2,1234567,'example.test','token','NEVER_EXPORT');
           CREATE TABLE downloads(id INTEGER,start_time INTEGER,end_time INTEGER,target_path TEXT);
           INSERT INTO downloads VALUES(5,11644473599999999,11644473600000000,'test.txt');").unwrap();
        let m = metadata(tmp.path()).unwrap();
        assert_eq!(
            m["browser.firefox.cookies.firstUtc"],
            "1969-12-31T23:59:59.999999Z"
        );
        assert_eq!(
            m["browser.firefox.cookies.lastUtc"],
            "1970-01-01T00:00:01.234567Z"
        );
        assert_eq!(
            m["browser.chromium.downloads.firstUtc"],
            "1969-12-31T23:59:59.999999Z"
        );
        assert!(!m
            .values()
            .any(|v| v.contains("SENSITIVE_CONTROL") || v.contains("NEVER_EXPORT")));
    }

    #[test]
    fn sqlite_enrichment_rejects_changed_size_even_without_inventory_hint() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let db = Connection::open(tmp.path()).unwrap();
        db.execute_batch("CREATE TABLE entries(data);").unwrap();
        let input: HashSourceInput =
            serde_json::from_value(serde_json::json!({"path":tmp.path()})).unwrap();
        tauri::async_runtime::block_on(async {
            let mut artifact =
                crate::commands::artifacts::artifact_extract_source(input.clone(), None)
                    .await
                    .unwrap();
            db.execute_batch("INSERT INTO entries VALUES(zeroblob(50000));")
                .unwrap();
            enrich_sqlite_artifact_metadata(&input, &mut artifact)
                .await
                .unwrap();
            assert_eq!(artifact.metadata["sqlite.schemaStatus"], "unavailable");
            assert!(artifact.metadata["sqlite.schemaError"].contains("size changed"));
            assert!(!artifact.metadata.contains_key("sqlite.sourceSha256"));
        });
    }

    #[test]
    fn malformed_browser_rows_do_not_discard_other_profiles_or_database_metadata() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let db = Connection::open(tmp.path()).unwrap();
        db.execute_batch(
            "CREATE TABLE downloads(id INTEGER,start_time INTEGER,end_time INTEGER,target_path TEXT);
             INSERT INTO downloads VALUES(1,11644473600000002,NULL,'a'),(2,'bad',NULL,'b');
             CREATE TABLE moz_cookies(id INTEGER,creationTime INTEGER,host TEXT,name TEXT);
             INSERT INTO moz_cookies VALUES(1,1,'example.test','id');",
        )
        .unwrap();
        let m = metadata(tmp.path()).unwrap();
        assert_eq!(m["sqlite.schemaStatus"], "read");
        assert_eq!(m["sqlite.totalRows"], "3");
        assert!(m.contains_key("sqlite.sourceSha256"));
        assert!(m["browser.chromium.downloads.status"].starts_with("rows unavailable"));
        assert!(!m.contains_key("browser.chromium.downloads.count"));
        assert!(!m.contains_key("browser.chromium.downloads.rowsSha256"));
        assert_eq!(m["browser.firefox.cookies.count"], "1");
    }

    #[test]
    fn missing_table_corrupted_body_and_truncated_pages_are_errors() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("data");
        let db = Connection::open(&p).unwrap();
        db.execute_batch("CREATE TABLE \"a table\"(id INTEGER, doubled INTEGER AS (id*2)); INSERT INTO \"a table\"(id) VALUES(4);").unwrap();
        drop(db);
        assert!(query_table_rows(&p, "missing", 0, 2).is_err());
        assert_eq!(get_database_info(&p).unwrap().tables[0].column_count, 2);
        let mut b = fs::read(&p).unwrap();
        b[100] = 0xFE;
        fs::write(&p, &b).unwrap();
        assert!(metadata(&p).is_err());
        fs::write(&p, &b[..b.len() - 1]).unwrap();
        assert!(metadata(&p).unwrap_err().contains("Incomplete SQLite page"));
    }
}
