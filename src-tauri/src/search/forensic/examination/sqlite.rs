//! Generic SQLite falls back to a bounded sample of physical user tables.
//! Never query views, shadow tables, virtual tables or generated expressions.
//! Browser profiles use their own field allowlists before this fallback.
use super::{bound, browser, ArtifactView, Record};
use rusqlite::{Connection, Result};

const TABLES: usize = 64;
const COLS: usize = 32;
const PER_TABLE: usize = 2_048;

fn quote(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

fn excluded(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.is_empty()
        || name.len() > 160
        || name.contains('\0')
        || [
            "password",
            "passwd",
            "cookie",
            "autofill",
            "moz_formhistory",
            "login",
            "secret",
            "token",
            "credential",
            "private_key",
            "credit_card",
            "payment",
        ]
        .iter()
        .any(|s| name.contains(s))
}

pub(super) fn rows(db: &Connection) -> Result<Option<ArtifactView>> {
    let mut view = ArtifactView::new(
        "SQLite records",
        "Sample of physical tables in the main database. Separate journals, WAL files, views, generated fields, BLOBs, large values and selected sensitive fields are excluded. Row numbers refer to the table scan.",
    );
    let mut tables = db.prepare(
        "SELECT s.name, s.rootpage FROM main.sqlite_schema s
         JOIN pragma_table_list t ON t.schema='main' AND t.name=s.name AND t.type='table'
         WHERE s.type='table' AND s.rootpage>0 AND s.name NOT GLOB 'sqlite_*'
         LIMIT ?1",
    )?;
    let mut list = tables.query([TABLES + 1])?;
    let mut seen = 0;
    let mut recognized = false;
    while let Some(item) = list.next()? {
        if seen == TABLES {
            view.truncated = true;
            break;
        }
        seen += 1;
        let table: String = item.get(0)?;
        let root: u64 = item.get(1)?;
        if excluded(&table) {
            continue;
        }
        let mut names = browser::columns(db, &table)?;
        names.retain(|n| !excluded(n));
        if names.is_empty() {
            continue;
        }
        if names.len() > COLS {
            view.truncated = true;
            names.truncate(COLS);
        }
        recognized = true;
        // Quote every identifier, including embedded quotes. Never splice SQL
        // from sqlite_schema. octet_length can check a stored TEXT size before
        // SQLite materializes its overflow pages.
        let projection = names.iter().map(|name| {
            let col = format!("t.{}", quote(name));
            format!("CASE WHEN typeof({col}) IN ('integer','real','text') AND octet_length({col})<=65536 THEN substr(CAST({col} AS TEXT),1,4097) END")
        }).collect::<Vec<_>>().join(",");
        let sql = format!(
            "SELECT {projection} FROM main.{} AS t NOT INDEXED LIMIT ?1",
            quote(&table)
        );
        let mut stmt = db.prepare(&sql)?;
        let mut rows = stmt.query([PER_TABLE + 1])?;
        let mut n = 0;
        while let Some(item) = rows.next()? {
            if n == PER_TABLE {
                view.truncated = true;
                break;
            }
            n += 1;
            let mut row = Record::new(
                format!("sqlite-{root}-{n}"),
                &table,
                &format!("{table} · row {n}"),
            );
            let mut numeric = true;
            for (col, name) in names.iter().enumerate() {
                if let Ok(value) = item.get_ref(col)?.as_str() {
                    if value.trim().is_empty() {
                        continue;
                    }
                    if row.fields.is_empty() || (numeric && value.parse::<f64>().is_err()) {
                        row.title = bound(value, 512);
                        numeric = value.parse::<f64>().is_ok();
                    }
                    row.field(name, value);
                }
            }
            if row.fields.is_empty() {
                continue;
            }
            row.field("Source table", &table);
            if !view.push(row) {
                return Ok(Some(view));
            }
        }
    }
    Ok(recognized.then_some(view))
}

pub(in super::super) fn text(db: &rusqlite::Connection) -> rusqlite::Result<Option<String>> {
    let Some(view) = rows(db)? else {
        return Ok(None);
    };
    let mut text = String::new();
    for row in view.records {
        for (_, value) in row.fields {
            text.push_str(&value);
            text.push('\n');
            if text.len() >= super::super::MAX_STREAM_TEXT_BYTES {
                return Ok(Some(text));
            }
        }
    }
    Ok(Some(text))
}
