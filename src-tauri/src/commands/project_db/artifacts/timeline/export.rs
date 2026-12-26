use super::{hash, publish, Result, LIMIT, SCOPE};
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use rusqlite::{params, Connection, OpenFlags};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::io::{BufWriter, Write};
use std::path::Path;

fn boundary(s: &str) -> Result<i64> {
    // Chrono discards digits beyond nanoseconds when parsing. Reject any
    // unrepresentable fraction first to prevent silent boundary widening.
    if s.split_once('.').is_some_and(|(_, f)| {
        f.bytes()
            .take_while(u8::is_ascii_digit)
            .skip(7)
            .any(|b| b != b'0')
    }) {
        return Err("Fraction is not a multiple of 100 ns".into());
    }
    let d = DateTime::parse_from_rfc3339(s)?;
    let n = d.timestamp_subsec_nanos();
    if n >= 1_000_000_000 || n % 100 != 0 || s.ends_with("-00:00") {
        return Err("Specify an explicit UTC offset and a representable 100 ns boundary".into());
    }
    let t = (d.timestamp() + 11_644_473_600) * 10_000_000 + i64::from(n / 100);
    if !(0..=LIMIT).contains(&t) {
        return Err("Time outside the supported UTC range".into());
    }
    Ok(t)
}

fn instant(t: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(
        t / 10_000_000 - 11_644_473_600,
        (t % 10_000_000) as u32 * 100,
    )
    .unwrap()
}

struct Filter {
    low: i64,
    high: i64,
    zone: Tz,
    kind: Option<String>,
    anchor: Option<i64>,
    center: Option<i64>,
    source: Option<i64>,
}
impl Filter {
    fn parse(db: &Connection, args: &[String]) -> Result<Self> {
        let mut f = Filter {
            low: 0,
            high: LIMIT,
            zone: chrono_tz::UTC,
            kind: None,
            anchor: None,
            center: None,
            source: None,
        };
        let mut radius = None;
        let mut seen = HashSet::new();
        for pair in args.chunks(2) {
            let [key, value] = pair else {
                return Err("Missing filter value".into());
            };
            if !seen.insert(key) {
                return Err("Duplicate filter".into());
            }
            match key.as_str() {
                "--zone" => f.zone = value.parse()?,
                "--start" => f.low = boundary(value)?,
                "--end" => f.high = boundary(value)?,
                "--kind" => f.kind = Some(value.clone()),
                "--anchor" => f.anchor = Some(value.parse()?),
                "--radius-ms" => radius = Some(value.parse::<u64>()?),
                _ => return Err("Unknown timeline option".into()),
            }
        }
        if f.low >= f.high {
            return Err("Empty or reversed time range".into());
        }
        match (f.anchor, radius) {
            (Some(id), Some(ms)) => {
                let r = i64::try_from(ms.checked_mul(10_000).ok_or("Radius overflow")?)?;
                let (t, source): (i64, i64) =
                    db.query_row("SELECT ticks,source FROM events WHERE id=?", [id], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })?;
                f.low = f.low.max(t.saturating_sub(r));
                f.high = f.high.min(t.saturating_add(r).saturating_add(1));
                f.center = Some(t);
                f.source = Some(source);
            }
            (None, None) => (),
            _ => return Err("Supply both --anchor and --radius-ms".into()),
        }
        Ok(f)
    }
}

#[derive(Serialize)]
struct Observation<'a> {
    evidence_id: &'a str,
    event_id: i64,
    ticks: String,
    utc: String,
    local: String,
    zone: &'a str,
    kind: String,
    path: String,
    mft: i64,
    sequence: i64,
    parent_mft: i64,
    record: String,
    detail: String,
    artifact_sha256: String,
    companions: String,
    si_fn_difference: bool,
    modified_before_creation: bool,
    caveats: String,
    anchor_id: Option<i64>,
    delta_ticks: Option<String>,
    relation: &'static str,
}

pub(super) fn write(path: &Path, digest: &str, dest: &Path, options: &[String]) -> Result<()> {
    let csv = dest.extension().is_some_and(|s| s == "csv");
    let report = dest.to_string_lossy().ends_with(".report.json");
    if !csv && !dest.extension().is_some_and(|s| s == "json") {
        return Err("Choose .csv, .json or .report.json".into());
    }
    if hash(path)? != digest {
        return Err("Timeline digest mismatch".into());
    }
    for ext in ["-journal", "-wal", "-shm"] {
        let mut companion = path.as_os_str().to_owned();
        companion.push(ext);
        if Path::new(&companion).try_exists()? {
            return Err("Expected a closed standalone timeline".into());
        }
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.execute_batch(
        "PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA cache_size=-131072; BEGIN;",
    )?;
    let (id, segments, sources, total): (String, String, i64, i64) = db.query_row(
        "SELECT evidence_id,segments,sources,observations FROM manifest WHERE version=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let f = Filter::parse(&db, options)?;
    let query="SELECT e.id,e.ticks,e.kind,e.record,e.detail,s.path,s.mft,s.seq,s.parent,s.sha256,s.companions,s.si_fn_difference,s.modified_before_creation,s.caveats,e.source
        FROM events e INDEXED BY chronological JOIN sources s ON s.id=e.source
        WHERE e.ticks>=?1 AND e.ticks<?2 AND (?3 IS NULL OR e.kind=?3) ORDER BY e.ticks,e.id";
    let mut stmt = db.prepare(query)?;
    let mut rows = stmt.query(params![f.low, f.high, f.kind])?;
    publish(dest, |temp| {
        let mut buf = BufWriter::with_capacity(256 * 1024, temp.as_file());
        let mut csv_writer = if csv {
            // Keep an explicit header even for a zero-hit range.
            let mut w = csv::WriterBuilder::new()
                .has_headers(false)
                .from_writer(temp.as_file());
            w.write_record([
                "evidence_id",
                "event_id",
                "ticks",
                "utc",
                "local",
                "zone",
                "kind",
                "path",
                "mft",
                "sequence",
                "parent_mft",
                "record",
                "detail",
                "artifact_sha256",
                "companions",
                "si_fn_difference",
                "modified_before_creation",
                "caveats",
                "anchor_id",
                "delta_ticks",
                "relation",
            ])?;
            Some(w)
        } else {
            None
        };
        if !csv && !report {
            buf.write_all(b"{\"events\":[\n")?;
        }
        let mut counts = BTreeMap::<String, u64>::new();
        let mut count = 0;
        let mut ties = 0i64;
        let mut first = None;
        let mut last = None;
        let mut with_caveats = 0i64;
        let mut same_source = 0i64;
        let mut other_source = 0i64;
        while let Some(row) = rows.next()? {
            let event_id = row.get(0)?;
            let t: i64 = row.get(1)?;
            let kind: String = row.get(2)?;
            let caveats: String = row.get(13)?;
            let source: i64 = row.get(14)?;
            if !caveats.is_empty() {
                with_caveats += 1;
            }
            let relation = match f.source {
                None => "",
                _ if Some(event_id) == f.anchor => "anchor",
                Some(x) if x == source => {
                    same_source += 1;
                    "same directory entry"
                }
                _ => {
                    other_source += 1;
                    "time window only"
                }
            };
            if last == Some(t) {
                ties += 1;
            }
            first.get_or_insert(t);
            last = Some(t);
            *counts.entry(kind.clone()).or_default() += 1;
            count += 1;
            if report {
                continue;
            }
            let d = instant(t);
            let item = Observation {
                evidence_id: &id,
                event_id,
                ticks: t.to_string(),
                utc: d.to_rfc3339_opts(chrono::SecondsFormat::Nanos, true),
                local: d
                    .with_timezone(&f.zone)
                    .format("%Y-%m-%dT%H:%M:%S%.9f%::z")
                    .to_string(),
                zone: f.zone.name(),
                kind,
                path: row.get(5)?,
                mft: row.get(6)?,
                sequence: row.get(7)?,
                parent_mft: row.get(8)?,
                record: row.get(3)?,
                detail: row.get(4)?,
                artifact_sha256: row.get(9)?,
                companions: row.get(10)?,
                si_fn_difference: row.get(11)?,
                modified_before_creation: row.get(12)?,
                caveats,
                anchor_id: f.anchor,
                delta_ticks: f.center.map(|a| (t - a).to_string()),
                relation,
            };
            if let Some(w) = csv_writer.as_mut() {
                w.serialize(&item)?;
            } else {
                if count > 1 {
                    buf.write_all(b",\n")?;
                }
                serde_json::to_writer(&mut buf, &item)?;
            }
        }
        if f.low == 0 && f.high == LIMIT && f.kind.is_none() && count != total {
            return Err("Incomplete timeline".into());
        }
        if let Some(mut w) = csv_writer {
            w.flush()?;
        } else {
            if !report {
                buf.write_all(b"\n],\"summary\":")?;
            }
            let warnings: i64 =
                db.query_row("SELECT count(*) FROM sources WHERE caveats<>''", [], |r| {
                    r.get(0)
                })?;
            let summary = serde_json::json!({
                "scope":SCOPE,"evidence_id":id,"index_sha256":digest,"segment_sha256":serde_json::from_str::<Vec<String>>(&segments)?,
                "source_count":sources,"sources_with_caveats":warnings,"index_count":total,"selected_count":count,
                "selected_with_caveats":with_caveats,"additional_equal_time_rows":ties,"by_kind":counts,
                "first_utc":first.map(instant),"last_utc":last.map(instant),
                "start_inclusive":f.low.to_string(),"end_exclusive":f.high.to_string(),"kind":f.kind,
                "zone":f.zone.name(),"anchor_id":f.anchor,"anchor_ticks":f.center.map(|t|t.to_string()),
                "same_entry_neighbors":same_source,"time_only_neighbors":other_source
            });
            serde_json::to_writer_pretty(&mut buf, &summary)?;
            if !report {
                buf.write_all(b"}")?;
            }
        }
        buf.flush()?;
        if hash(path)? != digest {
            return Err("Index changed during export".into());
        }
        Ok(())
    })
}
