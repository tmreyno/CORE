use super::*;
use crate::common::EvidenceSourceResult;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Sparse {
    prefix: Vec<u8>,
    tail: Vec<u8>,
    size: u64,
    read: AtomicUsize,
}

impl Sparse {
    fn new(prefix: Vec<u8>, tail: Vec<u8>, size: u64) -> Arc<Self> {
        Arc::new(Self {
            prefix,
            tail,
            size,
            read: AtomicUsize::new(0),
        })
    }
}

impl EvidenceByteSource for Sparse {
    fn source_ref(&self) -> EvidenceSourceRef {
        EvidenceSourceRef::LocalFile {
            path: "fixture".to_string(),
        }
    }
    fn len(&self) -> EvidenceSourceResult<u64> {
        Ok(self.size)
    }
    fn read_range(&self, offset: u64, size: usize) -> EvidenceSourceResult<Vec<u8>> {
        assert!(size <= 65536);
        self.read.fetch_add(size, Ordering::Relaxed);
        // Short reads are legal. The absent middle must never be requested.
        let start = self.size - self.tail.len() as u64;
        let data = if offset >= start {
            &self.tail[(offset - start) as usize..]
        } else {
            self.prefix.get(offset as usize..).unwrap_or_default()
        };
        Ok(data[..size.min(1337).min(data.len())].to_vec())
    }
}

fn sqlite(sql: &str) -> Vec<u8> {
    let file = tempfile::NamedTempFile::new().unwrap();
    let db = rusqlite::Connection::open(file.path()).unwrap();
    db.execute_batch("PRAGMA page_size=4096;").unwrap();
    db.execute_batch(sql).unwrap();
    drop(db);
    std::fs::read(file.path()).unwrap()
}

#[test]
fn streamed_sqlite_reads_a_leaf_beyond_four_gib_and_never_copies_the_file() {
    let mut prefix = sqlite(
        "CREATE TABLE notes(id INTEGER PRIMARY KEY,body TEXT,password TEXT);
        WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<100)
        INSERT INTO notes SELECT i,printf('%0200d',i),'private' FROM n;
        INSERT INTO notes(body) VALUES('last-record-marker');
        CREATE VIEW v AS SELECT 'made-up' AS body;",
    );
    // Move the rightmost leaf of table page 2 beyond 4 GiB. The unreferenced
    // intervening pages are intentionally unreadable in this test source.
    let last = 1_048_602u32;
    let size = u64::from(last) * 4096;
    assert_eq!(prefix[4096], 5);
    let page = u32::from_be_bytes(prefix[4104..4108].try_into().unwrap()) as usize;
    let tail = prefix[(page - 1) * 4096..page * 4096].to_vec();
    prefix[(page - 1) * 4096..page * 4096].fill(0);
    prefix[4104..4108].copy_from_slice(&last.to_be_bytes());
    prefix[28..32].copy_from_slice(&last.to_be_bytes());
    let source = Sparse::new(prefix, tail, size);
    let (text, status) = extract_stream(source.clone(), size, "sqlite3").unwrap();
    assert_eq!(status, "forensic");
    assert!(text.contains("last-record-marker"));
    assert!(!text.contains("private") && !text.contains("made-up"));
    let view = examination::inspect_stream(source.clone(), size, "sqlite3").unwrap();
    let json = serde_json::to_string(&view).unwrap();
    assert!(json.contains("last-record-marker") && json.contains("sqlite-2-101"));
    assert!(!json.contains("private") && !json.contains("made-up"));
    assert!(source.read.load(Ordering::Relaxed) < 512 * 1024);
}

#[test]
fn sqlite_parallel_readers_keep_sources_and_browser_allowlists_separate() {
    let handles: Vec<_> = (0..4)
        .map(|i| {
            std::thread::spawn(move || {
                let bytes = sqlite(&format!(
                    "CREATE TABLE urls(url TEXT,title TEXT);
            INSERT INTO urls VALUES('https://example.org','case-{i}');
            CREATE TABLE cookies(name TEXT,value TEXT);
            INSERT INTO cookies VALUES('locale','sensitive');
            CREATE TABLE ordinary(note TEXT);INSERT INTO ordinary VALUES('unrelated');"
                ));
                let size = bytes.len() as u64;
                let source = Sparse::new(bytes, vec![], size);
                let (text, status) = extract_stream(source.clone(), size, "").unwrap();
                assert_eq!(status, "forensic");
                assert_eq!(text, format!("https://example.org\ncase-{i}\nlocale\n"));
                let view = examination::inspect_stream(source, size, "").unwrap();
                let view = serde_json::to_string(&view).unwrap();
                assert!(view.contains(&format!("case-{i}")));
                assert!(!view.contains("sensitive") && !view.contains("unrelated"));
            })
        })
        .collect();
    for thread in handles {
        thread.join().unwrap();
    }
}

#[test]
fn sqlite_error_is_reported_as_io_failure() {
    let bytes = sqlite("CREATE TABLE notes(body TEXT); INSERT INTO notes VALUES('abc');");
    let size = bytes.len() as u64;
    let source = Sparse::new(bytes[..4096].to_owned(), vec![], size);
    assert!(extract_stream(source.clone(), size, "db")
        .unwrap_err()
        .contains("Short read"));
    assert!(examination::inspect_stream(source, size, "db")
        .unwrap_err()
        .contains("Short read"));
}

#[test]
fn sqlite_filters_generated_fields_blobs_and_oversized_text_and_quotes_identifiers() {
    let bytes = sqlite(
        r#"CREATE TABLE "case""s"(
        "my""note" TEXT, data BLOB, secret TEXT, generated TEXT AS ('computed'), large TEXT);
        INSERT INTO "case""s" VALUES('ok',CAST('blob-value' AS BLOB),'top-secret',printf('oversize%070000d',1));"#,
    );
    let size = bytes.len() as u64;
    let source = Sparse::new(bytes, vec![], size);
    let (text, status) = extract_stream(source, size, "db").unwrap();
    assert_eq!(status, "forensic");
    assert_eq!(text, "ok\ncase\"s\n");
}

#[test]
fn evtx_visits_only_live_chunks_in_a_large_preallocated_log() {
    let mut bytes = vec![0; 4096 + 65536];
    bytes[..8].copy_from_slice(b"ElfFile\0");
    bytes[24] = 1;
    bytes[32] = 128;
    bytes[36] = 1;
    bytes[38] = 3;
    bytes[41] = 16;
    bytes[42] = 1;
    let crc = crc32fast::hash(&bytes[..120]);
    bytes[124..128].copy_from_slice(&crc.to_le_bytes());
    let chunk = &mut bytes[4096..];
    chunk[..8].copy_from_slice(b"ElfChnk\0");
    chunk[40] = 128;
    chunk[49] = 2;
    let crc = crc32fast::hash(&[&chunk[..120], &chunk[128..512]].concat());
    chunk[124..128].copy_from_slice(&crc.to_le_bytes());
    let size = 256 * 1024 * 1024;
    let source = Sparse::new(bytes, vec![], size);
    assert_eq!(
        extract_stream(source.clone(), size, "evtx").unwrap().1,
        "empty_text"
    );
    let view = examination::inspect_stream(source.clone(), size, "evtx").unwrap();
    assert!(serde_json::to_string(&view)
        .unwrap()
        .contains("Unused space"));
    assert!(source.read.load(Ordering::Relaxed) < 5 * 1024 * 1024);
}

#[test]
fn sqlite_wal_header_reads_main_pages_without_writes_or_attachments() {
    let mut bytes = sqlite("CREATE TABLE notes(body TEXT); INSERT INTO notes VALUES('main-copy');");
    // SQLite version 2 in the header indicates WAL mode. Only the main file
    // is presented to the artifact reader, regardless of external sidecars.
    bytes[18..20].copy_from_slice(&[2, 2]);
    let size = bytes.len() as u64;
    let source = Sparse::new(bytes, vec![], size);
    let result = stream::with_reader(source, size, |reader| {
        browser::query(reader, |db| {
            assert!(db
                .execute_batch("ATTACH DATABASE ':memory:' AS extra")
                .is_err());
            assert!(db.execute_batch("UPDATE notes SET body='changed'").is_err());
            db.query_row("SELECT body FROM notes", [], |row| row.get::<_, String>(0))
                .map(Some)
        })
    });
    assert_eq!(result.unwrap().unwrap(), "main-copy");
}
