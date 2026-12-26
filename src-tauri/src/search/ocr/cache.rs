//! Per-page OCR is a derivative of a specific source, independent of the
//! compact text sample maintained by the normal evidence index.
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::Path, time::Duration};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfSource {
    pub container_path: String,
    pub entry_path: String,
    pub size: u64,
    pub data_addr: Option<u64>,
    pub item_addr: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageDocument {
    pub id: String,
    pub page_count: u32,
}

#[derive(Debug, Serialize)]
pub struct PageHit {
    pub page: u32,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct PageStatus {
    pub recognized: u32,
    pub empty: u32,
    pub failed: u32,
    pub sampled: u32,
    pub matches: u32,
    pub hits: Vec<PageHit>,
}

#[derive(Debug, Serialize)]
pub struct PageText {
    pub status: String,
    pub text: String,
}

pub(super) fn connect(index_dir: &Path, create: bool) -> Result<Connection, String> {
    let path = super::cache_path(index_dir);
    let parent = path.parent().unwrap();
    if create && !parent.exists() {
        if let Err(e) = std::fs::create_dir(parent) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(format!("Unable to create the PDF cache. {e}"));
            }
        }
    }
    if parent.is_symlink() || path.is_symlink() {
        return Err("A linked PDF cache cannot be opened".into());
    }
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let conn = Connection::open_with_flags(path, flags).map_err(|e| e.to_string())?;
    conn.busy_timeout(Duration::from_secs(3))
        .map_err(|e| e.to_string())?;
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON;")
        .map_err(|e| e.to_string())?;
    if create {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS documents (
                id TEXT PRIMARY KEY, container_path TEXT NOT NULL, entry_path TEXT NOT NULL,
                data_addr INTEGER, item_addr INTEGER, size INTEGER NOT NULL,
                sha256 TEXT NOT NULL, page_count INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS document_entry ON documents(container_path,entry_path);
             CREATE TABLE IF NOT EXISTS page_inventories (
                document_id TEXT PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
                stamp TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS pages (
                document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
                page INTEGER NOT NULL, status TEXT NOT NULL, text TEXT NOT NULL, folded TEXT NOT NULL,
                PRIMARY KEY(document_id,page)
             ) WITHOUT ROWID;"
        ).map_err(|e| format!("Unable to initialize the PDF cache. {e}"))?;
    }
    Ok(conn)
}

pub(super) fn register(
    conn: &mut Connection,
    source: &PdfSource,
    hash: &str,
    count: u32,
) -> Result<PageDocument, String> {
    let identity = serde_json::to_vec(&(source, hash)).map_err(|e| e.to_string())?;
    let id = format!("{:x}", Sha256::digest(identity));
    let stamp =
        crate::search::inventory::inventory(std::slice::from_ref(&source.container_path), true);
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    // A replacement with the same name and byte count must not inherit hits.
    tx.execute(
        "DELETE FROM documents WHERE container_path=? AND entry_path=?
                AND data_addr IS ? AND item_addr IS ? AND id<>?",
        params![
            source.container_path,
            source.entry_path,
            source.data_addr,
            source.item_addr,
            id
        ],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT OR IGNORE INTO documents
                (id,container_path,entry_path,data_addr,item_addr,size,sha256,page_count)
                VALUES(?,?,?,?,?,?,?,?)",
        params![
            id,
            source.container_path,
            source.entry_path,
            source.data_addr,
            source.item_addr,
            source.size,
            hash,
            count
        ],
    )
    .map_err(|e| e.to_string())?;
    if let Some(stamp) = stamp {
        tx.execute(
            "INSERT OR REPLACE INTO page_inventories(document_id, stamp) VALUES(?,?)",
            params![id, stamp],
        )
        .map_err(|e| e.to_string())?;
    } else {
        // Keep the exact PDF's local review usable, while excluding
        // unconfirmed or incomplete container sets from global results.
        tx.execute("DELETE FROM page_inventories WHERE document_id=?", [&id])
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(PageDocument {
        id,
        page_count: count,
    })
}

pub(super) fn lookup(conn: &Connection, id: &str) -> Result<(PdfSource, String, u32), String> {
    conn.query_row(
        "SELECT container_path,entry_path,size,data_addr,item_addr,sha256,page_count
                    FROM documents WHERE id=?",
        [id],
        |row| {
            Ok((
                PdfSource {
                    container_path: row.get(0)?,
                    entry_path: row.get(1)?,
                    size: row.get(2)?,
                    data_addr: row.get(3)?,
                    item_addr: row.get(4)?,
                },
                row.get(5)?,
                row.get(6)?,
            ))
        },
    )
    .map_err(|_| "This PDF changed. Reopen it to refresh page OCR.".into())
}

fn fold(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(super) fn store(
    conn: &Connection,
    id: &str,
    page: u32,
    status: &str,
    text: &str,
) -> Result<(), String> {
    // Commit each page separately. A cancellation or restart keeps all
    // completed pages, and a transient read failure keeps prior good text.
    conn.execute(
        "INSERT INTO pages(document_id,page,status,text,folded) VALUES(?,?,?,?,?)
                 ON CONFLICT(document_id,page) DO UPDATE SET status=excluded.status,
                 text=excluded.text,folded=excluded.folded
                 WHERE pages.status<>'ocr' OR excluded.status IN ('ocr','ocr_empty')",
        params![id, page, status, text, fold(text)],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub(super) fn text(conn: &Connection, id: &str, page: u32) -> Result<Option<PageText>, String> {
    conn.query_row(
        "SELECT status,text FROM pages WHERE document_id=? AND page=?",
        params![id, page],
        |row| {
            Ok(PageText {
                status: row.get(0)?,
                text: row.get(1)?,
            })
        },
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub(super) fn status(
    conn: &Connection,
    id: &str,
    query: &str,
    offset: u32,
) -> Result<PageStatus, String> {
    if query.len() > 2048 {
        return Err("Use a shorter search phrase".into());
    }
    let q = fold(query);
    let (recognized, empty, failed, sampled, matches) = conn
        .query_row(
            "SELECT count(*) FILTER(WHERE status='ocr'),count(*) FILTER(WHERE status='ocr_empty'),
                count(*) FILTER(WHERE status NOT IN ('ocr','ocr_empty')),
                count(*) FILTER(WHERE page BETWEEN 1 AND 3),
                count(*) FILTER(WHERE ?2='' OR instr(folded,?2)>0)
         FROM pages WHERE document_id=?1",
            params![id, q],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT page,status FROM pages
        WHERE document_id=?1 AND (?2='' OR instr(folded,?2)>0) ORDER BY page LIMIT 24 OFFSET ?3",
        )
        .map_err(|e| e.to_string())?;
    let hits = stmt
        .query_map(params![id, q, offset], |row| {
            Ok(PageHit {
                page: row.get(0)?,
                status: row.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(PageStatus {
        recognized,
        empty,
        failed,
        sampled,
        matches,
        hits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_identity_reopen_search_and_replacement() {
        let tmp = tempfile::tempdir().unwrap();
        let mut db = connect(tmp.path(), true).unwrap();
        let file = PdfSource {
            container_path: "sample.ad1".into(),
            entry_path: "notes.pdf".into(),
            size: 42,
            item_addr: Some(500),
            data_addr: Some(700),
        };
        let saved = register(&mut db, &file, "one", 122).unwrap();
        for page in 1..=26 {
            store(&db, &saved.id, page, "ocr", "Résumé\n   Notes <x>").unwrap();
        }
        store(&db, &saved.id, 27, "ocr_empty", "").unwrap();
        store(&db, &saved.id, 28, "ocr_failed", "").unwrap();
        store(&db, &saved.id, 1, "ocr_failed", "").unwrap();
        drop(db);
        let mut db = connect(tmp.path(), false).unwrap();
        let hits = status(&db, &saved.id, "RÉSUMÉ notes", 24).unwrap();
        assert_eq!(
            (hits.matches, hits.hits[0].page, hits.empty, hits.failed),
            (26, 25, 1, 1)
        );
        assert_eq!(
            text(&db, &saved.id, 1).unwrap().unwrap().text,
            "Résumé\n   Notes <x>"
        );
        assert_eq!(register(&mut db, &file, "one", 122).unwrap().id, saved.id);
        let other = register(
            &mut db,
            &PdfSource {
                item_addr: Some(501),
                ..file.clone()
            },
            "one",
            122,
        )
        .unwrap();
        assert_ne!(other.id, saved.id);
        let replaced = register(&mut db, &file, "two", 122).unwrap();
        assert_ne!(replaced.id, saved.id);
        assert!(text(&db, &saved.id, 1).unwrap().is_none());
        assert!(lookup(&db, &other.id).is_ok());
    }
}
