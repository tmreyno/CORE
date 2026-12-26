//! Supplemental page results are deliberately distinct from file hits.
//! They have their own page numbers and never inflate the Tantivy result count.
use super::{inventory, ocr, SearchIndex};
use rusqlite::{params, Connection, OpenFlags};
use std::collections::HashMap;

#[derive(serde::Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PageHit {
    container_path: String,
    path: String,
    page: u32,
    size: u64,
    data_addr: Option<u64>,
    item_addr: Option<u64>,
    excerpt: String,
}

fn query(
    index: &SearchIndex,
    term: &str,
    sources: &[String],
    offset: u32,
) -> Result<Vec<PageHit>, String> {
    let path = ocr::cache_path(&index.index_path);
    if !path.is_file() || sources.is_empty() {
        return Ok(vec![]);
    }
    if path.is_symlink() || path.parent().is_some_and(|p| p.is_symlink()) {
        return Err("Cannot search a linked page cache.".into());
    }
    let term = term
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if term.is_empty() || term.len() > 1024 {
        return Ok(vec![]);
    }
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(|e| e.to_string())?;
    db.execute_batch("PRAGMA trusted_schema=OFF;")
        .map_err(|e| e.to_string())?;
    let mut stmt=db.prepare("SELECT d.container_path,d.entry_path,d.data_addr,d.item_addr,d.size,p.page,i.stamp,
        substr(p.folded,max(1,instr(p.folded,?1)-70),180)
        FROM pages p JOIN documents d ON d.id=p.document_id JOIN page_inventories i ON i.document_id=d.id
        WHERE p.status='ocr' AND p.page BETWEEN 1 AND d.page_count AND instr(p.folded,?1)>0
        ORDER BY d.container_path,d.entry_path,d.id,p.page").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map(params![term], |r| {
            Ok((
                PageHit {
                    container_path: r.get(0)?,
                    path: r.get(1)?,
                    data_addr: r.get(2)?,
                    item_addr: r.get(3)?,
                    size: r.get(4)?,
                    page: r.get(5)?,
                    excerpt: r.get(7)?,
                },
                r.get::<_, String>(6)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut current = HashMap::new();
    let mut hits = Vec::new();
    let mut skip = offset;
    for row in rows {
        let (hit, stamp) = row.map_err(|e| e.to_string())?;
        if !sources.contains(&hit.container_path) || !hit.path.to_lowercase().ends_with(".pdf") {
            continue;
        }
        let live = current
            .entry(hit.container_path.clone())
            .or_insert_with(|| {
                inventory::inventory(std::slice::from_ref(&hit.container_path), true)
            });
        // v8 changes extraction only. Existing page recognition remains
        // valid when the exact segment inventory still matches.
        if !live.as_ref().is_some_and(|value| {
            value == &stamp
                || (stamp.starts_with("[\"core-image-index-v7-vision\"")
                    && value == &stamp.replacen("v7-vision", "v8-vision", 1))
        }) {
            continue;
        }
        if skip > 0 {
            skip -= 1;
            continue;
        }
        hits.push(hit);
        if hits.len() == 21 {
            break;
        }
    }
    Ok(hits)
}

#[tauri::command]
pub async fn search_recognized_pages(
    window: tauri::Window,
    term: String,
    sources: Vec<String>,
    offset: u32,
) -> Result<Vec<PageHit>, String> {
    let index = super::get_search_index(window.label()).ok_or("Open a project to search pages.")?;
    tauri::async_runtime::spawn_blocking(move || query(&index, &term, &sources, offset))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_page_hits_require_the_complete_unchanged_source_set() {
        let root = tempfile::tempdir().unwrap();
        let index = SearchIndex::open_or_create(&root.path().join("index")).unwrap();
        // Only segment discovery is needed. No evidence or OCR engine is used.
        let primary = root.path().join("source.ad1");
        let second = root.path().join("source.ad2");
        let mut header = vec![0u8; 65_536];
        header[..16].copy_from_slice(b"ADSEGMENTEDFILE\0");
        header[0x18] = 1;
        header[0x1c] = 2;
        header[0x22] = 1;
        header[0x200..0x210].copy_from_slice(b"ADLOGICALIMAGE\0\0");
        std::fs::write(&primary, &header).unwrap();
        header[0x18] = 2;
        std::fs::write(&second, &header).unwrap();
        let sources = [primary.to_string_lossy().into_owned()];
        let stamp = inventory::inventory(&sources, true).unwrap();

        let cache = ocr::cache_path(&index.index_path);
        std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
        let db = Connection::open(cache).unwrap();
        db.execute_batch(
            "CREATE TABLE documents(id,container_path,entry_path,data_addr,item_addr,size,page_count);
             CREATE TABLE pages(document_id,page,status,folded);
             CREATE TABLE page_inventories(document_id,stamp);
             INSERT INTO pages VALUES('doc',4,'ocr','memory hierarchy'),
                                     ('doc',5,'ocr_failed','memory hierarchy'),
                                     ('doc',8,'ocr','memory hierarchy');",
        ).unwrap();
        db.execute(
            "INSERT INTO documents VALUES('doc',?,'notes.pdf',123,456,789,6)",
            [&sources[0]],
        )
        .unwrap();
        db.execute("INSERT INTO page_inventories VALUES('doc',?)", [&stamp])
            .unwrap();
        drop(db);

        let search = || query(&index, " MEMORY\nHierarchy ", &sources, 0).unwrap();
        let hits = search();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].page, 4);
        assert_eq!(
            (hits[0].data_addr, hits[0].item_addr),
            (Some(123), Some(456))
        );
        assert!(query(&index, "memory", &["other.ad1".into()], 0)
            .unwrap()
            .is_empty());

        #[cfg(all(target_os = "macos", core_macos_ocr))]
        {
            let db = Connection::open(ocr::cache_path(&index.index_path)).unwrap();
            db.execute(
                "UPDATE page_inventories SET stamp=?",
                [stamp.replacen("v8-vision", "v7-vision", 1)],
            )
            .unwrap();
            assert_eq!(
                search().len(),
                1,
                "upgrade must preserve existing page hits"
            );
        }
        header.push(0); // Detect a change even with coarse timestamp resolution.
        std::fs::write(&second, &header).unwrap();
        assert_ne!(inventory::inventory(&sources, true), Some(stamp));
        assert!(search().is_empty());
        std::fs::remove_file(&second).unwrap();
        assert!(search().is_empty());
    }
}
