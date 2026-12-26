//! Interpret the live rows of recognized browser schemas. Cookie payloads,
//! credentials and full browsing data are never copied into artifact metadata.
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};

const WEBKIT_EPOCH_US: i64 = 11_644_473_600_000_000;

struct Profile {
    key: &'static str,
    source: &'static str,
    tables: &'static [&'static str],
    offset: i64,
    sql: &'static str,
}

// Columns in every query are source key, original timestamp, target and
// secondary identifier. Never select a credential or cookie value.
const PROFILES:&[Profile]=&[
    Profile{key:"chromium.visits",source:"visits.id, visit_time, urls.url, visits.url",tables:&["visits","urls"],offset:WEBKIT_EPOCH_US,
        sql:"SELECT v.id,v.visit_time,u.url,CAST(v.url AS TEXT) FROM visits v LEFT JOIN urls u ON v.url=u.id ORDER BY v.id"},
    Profile{key:"chromium.downloads",source:"downloads.id, start_time, target_path, end_time",tables:&["downloads"],offset:WEBKIT_EPOCH_US,
        sql:"SELECT id,start_time,target_path,CAST(end_time AS TEXT) FROM downloads ORDER BY id"},
    Profile{key:"chromium.cookies",source:"cookies.rowid, creation_utc, host_key, name",tables:&["cookies"],offset:WEBKIT_EPOCH_US,
        sql:"SELECT rowid,creation_utc,host_key,name FROM cookies ORDER BY rowid"},
    Profile{key:"firefox.visits",source:"moz_historyvisits.id, visit_date, moz_places.url, place_id",tables:&["moz_historyvisits","moz_places"],offset:0,
        sql:"SELECT v.id,v.visit_date,p.url,CAST(v.place_id AS TEXT) FROM moz_historyvisits v LEFT JOIN moz_places p ON p.id=v.place_id ORDER BY v.id"},
    Profile{key:"firefox.cookies",source:"moz_cookies.id, creationTime, host, name",tables:&["moz_cookies"],offset:0,
        sql:"SELECT id,creationTime,host,name FROM moz_cookies ORDER BY id"},
    Profile{key:"firefox.downloadAnnotations",source:"moz_annos.id, dateAdded, content, moz_places.url",tables:&["moz_annos","moz_anno_attributes","moz_places"],offset:0,
        sql:"SELECT a.id,a.dateAdded,a.content,p.url FROM moz_annos a JOIN moz_anno_attributes k ON k.id=a.anno_attribute_id LEFT JOIN moz_places p ON p.id=a.place_id WHERE k.name='downloads/destinationFileURI' ORDER BY a.id"},
];

fn utc(raw: i64, epoch: i64) -> Option<DateTime<Utc>> {
    // Zero is commonly an unset timestamp in these schemas.
    if raw == 0 || (epoch != 0 && raw < 0) {
        return None;
    }
    DateTime::from_timestamp_micros(raw.checked_sub(epoch)?)
}

pub(super) fn summarize(
    conn: &Connection,
    metadata: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let tables = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table'")
        .and_then(|mut stmt| {
            stmt.query_map([], |r| r.get::<_, String>(0))?
                .collect::<Result<HashSet<_>, _>>()
        })
        .map_err(|e| e.to_string())?;
    for profile in PROFILES {
        if !tables.contains(profile.tables[0]) {
            continue;
        }
        let prefix = format!("browser.{}", profile.key);
        if !profile.tables.iter().all(|key| tables.contains(*key)) {
            metadata.insert(
                format!("{prefix}.status"),
                "required related table absent".into(),
            );
            continue;
        }
        let mut stmt = match conn.prepare(profile.sql) {
            Ok(s) => s,
            Err(e) => {
                metadata.insert(
                    format!("{prefix}.status"),
                    format!("schema unavailable: {e}"),
                );
                continue;
            }
        };
        // SQLite allows mixed storage classes. A malformed optional profile
        // must not discard the snapshot hash, schema or other valid profiles.
        if let Err(error) = summarize_rows(&mut stmt, profile, &prefix, metadata) {
            metadata.insert(
                format!("{prefix}.status"),
                format!("rows unavailable: {error}"),
            );
        }
    }
    Ok(())
}

fn summarize_rows(
    stmt: &mut rusqlite::Statement<'_>,
    profile: &Profile,
    prefix: &str,
    metadata: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let mut cursor = stmt.query([]).map_err(|e| e.to_string())?;
    let mut count = 0u64;
    let mut missing_target = 0u64;
    let mut invalid_time = 0u64;
    let mut first = None;
    let mut last = None;
    let mut hash = Sha256::new();
    let mut previous = None;
    while let Some(row) = cursor.next().map_err(|e| e.to_string())? {
        let id: i64 = row.get(0).map_err(|e| e.to_string())?;
        if previous.is_some_and(|value| value >= id) {
            return Err(format!("{prefix} repeated or unordered source identity"));
        }
        previous = Some(id);
        let raw: Option<i64> = row.get(1).map_err(|e| e.to_string())?;
        let target: Option<String> = row.get(2).map_err(|e| e.to_string())?;
        let detail: Option<String> = row.get(3).map_err(|e| e.to_string())?;
        if target.as_deref().is_none_or(str::is_empty) {
            missing_target += 1;
        }
        let time = raw.and_then(|value| utc(value, profile.offset));
        if let Some(t) = time {
            first = Some(first.unwrap_or(t).min(t));
            last = Some(last.unwrap_or(t).max(t));
        } else {
            invalid_time += 1;
        }
        let normalized = time.map(|t| t.to_rfc3339_opts(SecondsFormat::Micros, true));
        hash.update(
            serde_json::to_vec(&(id, raw, target, detail, normalized))
                .map_err(|e| e.to_string())?,
        );
        hash.update(b"\n");
        count += 1;
    }
    let mut put = |name: &str, value: String| {
        metadata.insert(format!("{prefix}.{name}"), value);
    };
    put("sourceFields", profile.source.into());
    put(
        "epoch",
        if profile.offset == 0 {
            "Unix microseconds"
        } else {
            "1601 UTC microseconds"
        }
        .into(),
    );
    put("count", count.to_string());
    put("unavailableTimes", invalid_time.to_string());
    put("missingTargets", missing_target.to_string());
    put("rowsSha256", hex::encode(hash.finalize()));
    put(
        "status",
        if invalid_time + missing_target > 0 {
            "partial"
        } else {
            "live rows"
        }
        .into(),
    );
    if let (Some(start), Some(end)) = (first, last) {
        put(
            "firstUtc",
            start.to_rfc3339_opts(SecondsFormat::Micros, true),
        );
        put("lastUtc", end.to_rfc3339_opts(SecondsFormat::Micros, true));
    }
    Ok(())
}
