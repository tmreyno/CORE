//! Live browser timestamps from CORE's validated SQLite snapshot. The caller
//! stages the database with its sidecars, never an acquired shared-memory index.
//! Only mapped timestamp fields are interpreted. Expirations are schedules,
//! and aggregate "last visit" fields would double-count actual visits.
use super::Emit;
use crate::artifact_readers::database_viewer::{database_info, DatabaseSnapshot};
use rusqlite::types::ValueRef;
use sha2::{Digest, Sha256};
use std::path::Path;

struct Profile {
    tables: &'static [&'static str],
    key: &'static str,
    // The first three columns are the source key, target and optional
    // reference to a related table. Never select cookie or credential values.
    select: &'static str,
    from: &'static str,
    link: Option<&'static str>,
    fields: &'static [(&'static str, &'static str)],
    unix: bool,
}

const PROFILES: &[Profile] = &[
    Profile {
        tables: &["visits", "urls"],
        key: "id",
        select: "v.id, u.url, v.url",
        from: "visits v LEFT JOIN urls u ON u.id=v.url",
        link: Some("urls"),
        fields: &[("visit_time", "chromium.visit")],
        unix: false,
    },
    Profile {
        tables: &["downloads"],
        key: "id",
        select: "v.id, v.target_path, NULL",
        from: "downloads v",
        link: None,
        fields: &[
            ("start_time", "chromium.download_start"),
            ("end_time", "chromium.download_end"),
            ("last_access_time", "chromium.download_accessed"),
        ],
        unix: false,
    },
    Profile {
        tables: &["cookies"],
        key: "rowid",
        select: "v.rowid, v.host_key, NULL",
        from: "cookies v",
        link: None,
        fields: &[
            ("creation_utc", "chromium.cookie_created"),
            ("last_access_utc", "chromium.cookie_accessed"),
            ("last_update_utc", "chromium.cookie_updated"),
        ],
        unix: false,
    },
    Profile {
        tables: &["moz_historyvisits", "moz_places"],
        key: "id",
        select: "v.id, p.url, v.place_id",
        from: "moz_historyvisits v LEFT JOIN moz_places p ON p.id=v.place_id",
        link: Some("moz_places"),
        fields: &[("visit_date", "firefox.visit")],
        unix: true,
    },
    Profile {
        tables: &["moz_cookies"],
        key: "id",
        select: "v.id, v.host, NULL",
        from: "moz_cookies v",
        link: None,
        fields: &[
            ("creationTime", "firefox.cookie_created"),
            ("lastAccessed", "firefox.cookie_accessed"),
        ],
        unix: true,
    },
    Profile {
        tables: &["moz_annos", "moz_anno_attributes", "moz_places"],
        key: "id",
        select: "v.id, v.content, v.place_id",
        from: "moz_annos v JOIN moz_anno_attributes a ON a.id=v.anno_attribute_id
            WHERE a.name='downloads/destinationFileURI'",
        link: Some("moz_places"),
        fields: &[
            ("dateAdded", "firefox.download_annotation"),
            ("lastModified", "firefox.download_annotation_modified"),
        ],
        unix: true,
    },
];

// Chromium uses microseconds from 1601, Firefox microseconds from 1970.
// Zero commonly means unset in both. Never round a REAL to an integer.
fn ticks(raw: i64, unix: bool) -> Option<i64> {
    let offset = if unix { 11_644_473_600_000_000 } else { 0 };
    let value = raw.checked_add(offset)?.checked_mul(10)?;
    (raw != 0 && (1..=2_650_467_743_999_999_999).contains(&value)).then_some(value)
}

pub(super) fn collect(path: &Path, emit: &mut Emit<'_>) -> Result<Vec<String>, String> {
    let snapshot = match DatabaseSnapshot::local(path) {
        Ok(snapshot) => snapshot,
        Err(e) => return Ok(vec![format!("SQLite snapshot unavailable ({e})")]),
    };
    let info = match database_info(&snapshot) {
        Ok(info) => info,
        Err(e) => return Ok(vec![format!("SQLite validation failed ({e})")]),
    };
    let has_table = |name: &str| info.tables.iter().any(|table| table.name == name);
    let mut issues = Vec::new();
    let mut recognized = false;
    for p in PROFILES {
        let table = p.tables[0];
        if !has_table(table) {
            continue;
        }
        recognized = true;
        if !p.tables.iter().all(|t| has_table(t)) {
            issues.push(format!("SQLite {table} lacks a related table"));
            continue;
        }
        // Use only fixed identifiers from PROFILES, never names from evidence.
        let mut fields = Vec::new();
        let mut columns = p.select.to_string();
        for &(field, kind) in p.fields {
            let present: bool = snapshot.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name=?2 COLLATE NOCASE)",
                [table, field], |r| r.get(0)
            ).map_err(|e| e.to_string())?;
            if present {
                columns.push_str(&format!(", v.{field}"));
                fields.push((field, kind));
            } else {
                issues.push(format!("SQLite {table}.{field} not present in this schema"));
            }
        }
        if fields.is_empty() {
            continue;
        }
        let sql = format!("SELECT {columns} FROM {} ORDER BY v.{}", p.from, p.key);
        let mut stmt = match snapshot.conn.prepare(&sql) {
            Ok(stmt) => stmt,
            Err(e) => {
                issues.push(format!("SQLite {table} schema unavailable ({e})"));
                continue;
            }
        };
        let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
        let mut previous = None;
        let mut missing_target = 0u64;
        let mut missing_link = 0u64;
        let mut unavailable = vec![0u64; fields.len()];
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let id: i64 = row.get(0).map_err(|e| e.to_string())?;
            if previous.is_some_and(|v| v >= id) {
                return Err(format!(
                    "SQLite {table} ambiguous source key or related row"
                ));
            }
            previous = Some(id);
            let mut detail = String::new();
            if let Some(link) = p.link {
                match row.get_ref(2).map_err(|e| e.to_string())? {
                    ValueRef::Integer(key) => detail.push_str(&format!("{link}.id={key} ")),
                    _ => missing_link += 1,
                }
            }
            match row.get_ref(1).map_err(|e| e.to_string())? {
                ValueRef::Text(target) if !target.is_empty() => {
                    detail.push_str("target_sha256=");
                    detail.push_str(&hex::encode(Sha256::digest(target)));
                }
                _ => {
                    detail.push_str("target unavailable");
                    missing_target += 1;
                }
            }
            for (index, &(field, kind)) in fields.iter().enumerate() {
                let raw = row.get_ref(3 + index).map_err(|e| e.to_string())?;
                if let ValueRef::Integer(value) = raw {
                    if let Some(t) = ticks(value, p.unix) {
                        emit(t, kind, &format!("{table}.{}={id}/{field}", p.key), &detail)?;
                        continue;
                    }
                }
                unavailable[index] += 1;
            }
        }
        if missing_target + missing_link > 0 {
            issues.push(format!(
                "SQLite {table} missing targets={missing_target}, missing link IDs={missing_link}"
            ));
        }
        for ((field, _), count) in fields.iter().zip(unavailable) {
            if count != 0 {
                issues.push(format!(
                    "SQLite {table}.{field} unset or invalid timestamps={count}"
                ));
            }
        }
    }
    if !recognized {
        issues.push("SQLite has no supported browser timestamp schema".into());
    }
    Ok(issues)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn exact_epochs_and_unsupported_times() {
        assert_eq!(ticks(1, false), Some(10));
        assert_eq!(ticks(-1, true), Some(116_444_735_999_999_990));
        assert_eq!(ticks(1, true), Some(116_444_736_000_000_010));
        for unix in [true, false] {
            assert_eq!(ticks(0, unix), None);
            assert_eq!(ticks(i64::MAX, unix), None);
            assert_eq!(ticks(i64::MIN, unix), None);
        }
        assert_eq!(ticks(-1, false), None);
        assert_eq!(ticks(265_046_774_400_000_000, false), None);
    }

    #[test]
    fn wal_live_rows_preserve_simultaneous_fields_without_exposing_targets() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("test");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
             CREATE TABLE downloads(id INTEGER PRIMARY KEY,target_path,start_time,end_time);
             INSERT INTO downloads VALUES(1,'old',1,2);
             PRAGMA wal_checkpoint(TRUNCATE);
             BEGIN;
             DELETE FROM downloads;
             INSERT INTO downloads VALUES(2,'private',17,17),(3,NULL,0,17.1);
             COMMIT;
             BEGIN; DELETE FROM downloads;",
        )
        .unwrap();
        let mut got = Vec::new();
        let issues = collect(&path, &mut |t, k, r, d| {
            assert!(!d.contains("private"));
            got.push((t, k.to_string(), r.to_string()));
            Ok(())
        })
        .unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(
            got[0],
            (
                170,
                "chromium.download_start".into(),
                "downloads.id=2/start_time".into()
            )
        );
        assert_eq!(
            got[1],
            (
                170,
                "chromium.download_end".into(),
                "downloads.id=2/end_time".into()
            )
        );
        assert_eq!(
            issues
                .iter()
                .filter(|s| s.contains("unset or invalid"))
                .count(),
            2
        );
        assert_eq!(
            collect(&path, &mut |_, _, _, _| Err("cancel".into())).unwrap_err(),
            "cancel"
        );
    }
}
