//! Query a private snapshot. Do not open the original in SQLite, load
//! extensions, access WAL sidecars, evaluate views or index cookie values.
use super::{Parsed, FAILED, MAX_CONTENT_SIZE};
use rusqlite::{config::DbConfig, Connection, OpenFlags};
use std::io::Write;

pub(super) fn read(data: &[u8]) -> Parsed<String> {
    snapshot(data, fields)
}

pub(super) fn snapshot<T>(
    data: &[u8],
    query: impl FnOnce(&Connection) -> rusqlite::Result<Option<T>>,
) -> Parsed<T> {
    if !data.starts_with(b"SQLite format 3\0") {
        return Err("unsupported");
    }
    let mut snapshot = tempfile::NamedTempFile::new().map_err(|_| FAILED)?;
    snapshot.write_all(data).map_err(|_| FAILED)?;
    let db = Connection::open_with_flags(snapshot.path(), OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| FAILED)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)
        .map_err(|_| FAILED)?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; PRAGMA temp_store=MEMORY;")
        .map_err(|_| FAILED)?;
    query(&db).map_err(|_| FAILED)?.ok_or("unsupported")
}

pub(super) fn columns(db: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    let physical: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name=? AND rootpage>0)",
        [table],
        |row| row.get(0),
    )?;
    if !physical {
        return Ok(Vec::new());
    }
    let mut stmt = db.prepare("SELECT name FROM pragma_table_xinfo(?) WHERE hidden=0")?;
    let rows = stmt.query_map([table], |r| r.get::<_, String>(0))?;
    rows.collect()
}

fn fields(db: &Connection) -> rusqlite::Result<Option<String>> {
    let mut output = String::new();
    let mut recognized = false;
    for (table, names) in [
        ("urls", &["url", "title"][..]),
        ("moz_places", &["url", "title"]),
        (
            "downloads",
            &[
                "target_path",
                "current_path",
                "full_path",
                "url",
                "referrer",
                "tab_url",
            ],
        ),
        ("downloads_url_chains", &["url"]),
        ("cookies", &["host_key", "name", "path"]),
        ("moz_cookies", &["host", "name", "path"]),
        ("moz_bookmarks", &["title"]),
        ("moz_formhistory", &["fieldname"]),
        ("favicons", &["url"]),
        ("autofill", &["name"]),
    ] {
        let columns = columns(db, table)?;
        // Both table and field identifiers originate in the fixed list above.
        let projection = names
            .iter()
            .filter(|&&name| columns.iter().any(|c| c == name))
            .map(|name| format!("substr([{name}],1,4096)"))
            .collect::<Vec<_>>();
        if projection.is_empty() {
            continue;
        }
        recognized = true;
        let mut stmt = db.prepare(&format!(
            "SELECT {} FROM [{table}] NOT INDEXED LIMIT 2048",
            projection.join(",")
        ))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            for col in 0..projection.len() {
                if let Ok(value) = row.get_ref(col)?.as_str() {
                    if !value.trim().is_empty() {
                        output.push_str(value);
                        output.push('\n');
                    }
                }
                if output.len() >= MAX_CONTENT_SIZE {
                    return Ok(Some(output));
                }
            }
        }
    }
    Ok(recognized.then_some(output))
}
