//! Read only whitelisted fields in physical tables. A URL summary's last
//! visit is not an additional visit. Cookie values and form values are excluded.
use super::*;
use rusqlite::{Connection, Result as SqlResult};

const PER_TABLE: usize = 2048;

#[derive(Clone, Copy)]
enum Clock {
    Chromium,
    Firefox,
    Safari,
}
impl Clock {
    fn date(self, raw: &str) -> Option<DateTime<Utc>> {
        if matches!(self, Self::Safari) {
            let seconds = raw.parse::<f64>().ok()?;
            if !seconds.is_finite() || seconds == 0.0 {
                return None;
            }
            return DateTime::from_timestamp_micros(
                ((seconds + 978_307_200.0) * 1_000_000.0).round() as i64,
            );
        }
        let micros = raw.parse::<i64>().ok()?;
        if micros == 0 {
            return None;
        }
        DateTime::from_timestamp_micros(match self {
            Self::Chromium => micros.checked_sub(11_644_473_600_000_000)?,
            _ => micros,
        })
    }
}

fn has(columns: &[String], name: &str) -> bool {
    columns.iter().any(|c| c.eq_ignore_ascii_case(name))
}

// All SQL identifiers below are static and internal. Restrict the join to
// indexed IDs to avoid scanning the entire URLs table for each visit.
fn visits(db: &Connection, view: &mut ArtifactView, clock: Clock) -> SqlResult<bool> {
    let (table, urls, key, time, kind) = match clock {
        Clock::Chromium => ("visits", "urls", "url", "visit_time", "Chromium visit"),
        Clock::Firefox => (
            "moz_historyvisits",
            "moz_places",
            "place_id",
            "visit_date",
            "Firefox visit",
        ),
        Clock::Safari => (
            "history_visits",
            "history_items",
            "history_item",
            "visit_time",
            "Safari visit",
        ),
    };
    let source = browser::columns(db, table)?;
    let targets = browser::columns(db, urls)?;
    if !has(&source, key) || !has(&source, time) || !has(&targets, "url") || !has(&targets, "id") {
        return Ok(false);
    }
    let indexed:bool=db.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_xinfo(?) WHERE name='id' AND pk=1 AND upper(type)='INTEGER')",
        [urls],|r|r.get(0))?;
    if !indexed {
        return Ok(false);
    }
    let title = if has(&source, "title") {
        "v.title"
    } else if has(&targets, "title") {
        "u.title"
    } else {
        "NULL"
    };
    let id = if has(&source, "id") { "v.id" } else { "NULL" };
    let sql = format!(
        "SELECT substr(CAST({id} AS TEXT),1,32),substr(CAST(v.[{time}] AS TEXT),1,64),
        substr(CAST(u.url AS TEXT),1,4097),substr(CAST({title} AS TEXT),1,4097)
        FROM [{table}] AS v NOT INDEXED LEFT JOIN [{urls}] AS u ON u.id=v.[{key}] LIMIT {}",
        PER_TABLE + 1
    );
    let mut stmt = db.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    let mut n = 0;
    while let Some(values) = rows.next()? {
        if n == PER_TABLE {
            view.truncated = true;
            break;
        }
        let id = values.get::<_, Option<String>>(0)?.unwrap_or_default();
        let raw = values.get::<_, Option<String>>(1)?.unwrap_or_default();
        let url = values.get::<_, Option<String>>(2)?.unwrap_or_default();
        let title = values.get::<_, Option<String>>(3)?.unwrap_or_default();
        let mut row = Record::new(
            format!("{table}-{n}"),
            [&*title, &*url, kind]
                .into_iter()
                .find(|v| !v.is_empty())
                .unwrap_or(kind),
            kind,
        );
        row.field("URL", &url);
        row.field("Page title", &title);
        row.field("Visit ID", &id);
        row.field("Source table", table);
        row.field(time, &raw);
        row.time("Visit", clock.date(&raw));
        if !view.push(row) {
            break;
        }
        n += 1;
    }
    Ok(true)
}

pub(super) fn read(data: &[u8]) -> Parsed<ArtifactView> {
    browser::snapshot(data, |db| {
        let mut view=ArtifactView::new("Browser records","Visits and URL summaries are separate records. This view reads the database only, without WAL sidecars, cookie values or saved form values.");
        let mut recognized = false;
        for clock in [Clock::Chromium, Clock::Firefox, Clock::Safari] {
            recognized |= visits(db, &mut view, clock)?;
        }
        let sources: &[(&str, &str, &[&str])] = &[
            (
                "urls",
                "URL summary",
                &["title", "url", "visit_count", "last_visit_time"],
            ),
            (
                "moz_places",
                "URL summary",
                &["title", "url", "visit_count", "last_visit_date"],
            ),
            ("history_items", "URL summary", &["url", "visit_count"]),
            (
                "downloads",
                "Download",
                &[
                    "target_path",
                    "current_path",
                    "full_path",
                    "url",
                    "referrer",
                    "tab_url",
                    "start_time",
                    "end_time",
                ],
            ),
            (
                "downloads_url_chains",
                "Download URL",
                &["url", "chain_index", "id"],
            ),
            (
                "moz_bookmarks",
                "Bookmark",
                &["title", "dateAdded", "lastModified"],
            ),
            (
                "cookies",
                "Cookie metadata",
                &[
                    "host_key",
                    "name",
                    "path",
                    "creation_utc",
                    "last_access_utc",
                ],
            ),
            (
                "moz_cookies",
                "Cookie metadata",
                &["host", "name", "path", "creationTime", "lastAccessed"],
            ),
            (
                "moz_formhistory",
                "Form field",
                &["fieldname", "firstUsed", "lastUsed"],
            ),
            ("favicons", "Site icon", &["url"]),
            ("autofill", "Autofill field", &["name"]),
        ];
        for &(table, kind, allowed) in sources {
            let available = browser::columns(db, table)?;
            let names = allowed
                .iter()
                .copied()
                .filter(|s| has(&available, s))
                .collect::<Vec<_>>();
            if names.is_empty() {
                continue;
            }
            recognized = true;
            let projection = names
                .iter()
                .map(|s| format!("substr(CAST([{s}] AS TEXT),1,4097)"))
                .collect::<Vec<_>>()
                .join(",");
            let mut stmt = db.prepare(&format!(
                "SELECT {projection} FROM [{table}] NOT INDEXED LIMIT {}",
                PER_TABLE + 1
            ))?;
            let mut rows = stmt.query([])?;
            let mut n = 0;
            while let Some(fields) = rows.next()? {
                if n == PER_TABLE {
                    view.truncated = true;
                    break;
                }
                let mut row = Record::new(format!("{table}-{n}"), kind, kind);
                let mut titled = false;
                for (col, &name) in names.iter().enumerate() {
                    let Some(value) = fields.get::<_, Option<String>>(col)? else {
                        continue;
                    };
                    if value.trim().is_empty() {
                        continue;
                    }
                    row.field(name, &value);
                    let clock = if table.starts_with("moz_") {
                        Clock::Firefox
                    } else {
                        Clock::Chromium
                    };
                    let label = match name {
                        "last_visit_time" | "last_visit_date" => "Last visit",
                        "creation_utc" | "creationTime" => "Cookie created",
                        "last_access_utc" | "lastAccessed" => "Last cookie access",
                        "firstUsed" => "First use",
                        "lastUsed" => "Last use",
                        "dateAdded" => "Bookmark added",
                        "lastModified" => "Bookmark modified",
                        "start_time" => "Download started",
                        "end_time" => "Download ended",
                        _ => {
                            if !titled {
                                row.title = bound(&value, 512);
                                titled = true;
                            }
                            continue;
                        }
                    };
                    row.time(label, clock.date(&value));
                }
                n += 1;
                if row.fields.is_empty() {
                    continue;
                }
                row.field("Source table", table);
                if !view.push(row) {
                    return Ok(Some(view));
                }
            }
        }
        Ok(recognized.then_some(view))
    })
}
