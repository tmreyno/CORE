use super::*;
use std::{
    collections::BTreeSet,
    io::{Cursor, Write},
};

const EPOCH: u64 = 116_444_736_000_000_000;

fn put(data: &mut [u8], at: usize, v: u32) {
    data[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn time(data: &mut [u8], at: usize, v: u64) {
    data[at..at + 8].copy_from_slice(&v.to_le_bytes());
}
fn shortcut() -> Vec<u8> {
    let mut bytes = b"\x4c\0\0\0\x01\x14\x02\0\0\0\0\0\xc0\0\0\0\0\0\0\x46".to_vec();
    bytes.resize(76, 0);
    put(&mut bytes, 20, 0x88);
    time(&mut bytes, 28, EPOCH + 3);
    time(&mut bytes, 36, u64::MAX);
    time(&mut bytes, 44, EPOCH + 1);
    bytes.extend(b"\x03\0D\0O\0C\0\0\0\0\0slack");
    bytes
}
#[test]
fn shortcut_preserves_ticks_omits_slack_and_does_not_infer_launches() {
    let data = shortcut();
    let view = parse("case.LNK", &data).unwrap();
    let row = &view.records[0];
    assert_eq!(row.title, "DOC");
    assert_eq!(row.times.len(), 2);
    assert_eq!(
        row.times[0],
        ("Target modified", "1970-01-01T00:00:00.000000100Z".into())
    );
    assert_eq!(
        row.times[1],
        ("Target created", "1970-01-01T00:00:00.000000300Z".into())
    );
    assert!(!serde_json::to_string(&row).unwrap().contains("slack"));
    let view = parse("list.customDestinations-ms", &[data.clone(), data].concat()).unwrap();
    assert_eq!(view.records.len(), 2);
    assert_ne!(view.records[0].id, view.records[1].id);
}

#[test]
fn destination_link_uses_stream_number_not_serialization_order() {
    let mut dest = vec![0u8; 32];
    put(&mut dest, 0, 1);
    put(&mut dest, 4, 2);
    for n in [12, 10] {
        let mut row = vec![0; 114];
        put(&mut row, 88, n);
        time(&mut row, 100, EPOCH + n as u64);
        row[112] = 1;
        dest.extend(row);
        dest.extend([b'A', 0]);
    }
    let mut doc = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    doc.create_stream("/DestList")
        .unwrap()
        .write_all(&dest)
        .unwrap();
    doc.create_stream("/a")
        .unwrap()
        .write_all(&shortcut())
        .unwrap();
    let view = parse("j.automaticDestinations-ms", &doc.into_inner().into_inner()).unwrap();
    assert_eq!(view.records.len(), 2);
    let row = view.records.iter().find(|r| r.id == "jump-a").unwrap();
    assert_eq!(row.title, "DOC");
    assert_eq!(
        row.times[0],
        (
            "Destination modified",
            "1970-01-01T00:00:00.000001000Z".into()
        )
    );
    assert_eq!(row.times[1].0, "Target modified");
}

#[test]
fn prefetch_separates_times_from_referenced_paths() {
    let mut pf = vec![0; 304];
    put(&mut pf, 0, 26);
    pf[4..8].copy_from_slice(b"SCCA");
    pf[16..22].copy_from_slice(b"R\0U\0N\0");
    put(&mut pf, 84, 304);
    put(&mut pf, 100, 304);
    put(&mut pf, 104, 8);
    put(&mut pf, 208, 10);
    time(&mut pf, 128, EPOCH + 2);
    time(&mut pf, 136, EPOCH + 1);
    pf.extend(b"D\0L\0L\0\0\0");
    put(&mut pf, 12, 312);
    let view = parse("example.PF", &pf).unwrap();
    assert_eq!(view.records.len(), 3);
    assert_eq!(view.records[0].title, "RUN");
    assert_eq!(view.records[1].times.len(), 1);
    assert!(view.records[0]
        .fields
        .contains(&("Recorded run count".into(), "10".into())));
    assert_eq!(view.records[2].title, "DLL");
    assert!(view.records[2].times.is_empty());
    assert!(parse("compressed.pf", b"MAM\x04")
        .unwrap_err()
        .contains("Compressed"));
}

fn sqlite(sql: &str) -> Vec<u8> {
    let file = tempfile::NamedTempFile::new().unwrap();
    rusqlite::Connection::open(file.path())
        .unwrap()
        .execute_batch(sql)
        .unwrap();
    std::fs::read(file.path()).unwrap()
}

#[test]
fn visits_use_distinct_epochs_and_never_expose_cookie_values_or_evaluate_views() {
    let bytes=sqlite("CREATE TABLE urls(id INTEGER PRIMARY KEY,url TEXT,title TEXT,last_visit_time INTEGER);
        INSERT INTO urls VALUES (21,'https://one.test','First',11644473600000001);
        CREATE TABLE visits(id INTEGER PRIMARY KEY,url INTEGER,visit_time INTEGER);
        INSERT INTO visits VALUES (3,21,11644473600000001);
        CREATE TABLE moz_places(id INTEGER PRIMARY KEY,url TEXT,title TEXT);
        INSERT INTO moz_places VALUES (12,'https://two.test','Second');
        CREATE TABLE moz_historyvisits(id INTEGER PRIMARY KEY,place_id INTEGER,visit_date INTEGER);
        INSERT INTO moz_historyvisits VALUES (17,12,1);
        CREATE TABLE history_items(id INTEGER PRIMARY KEY,url TEXT);
        INSERT INTO history_items VALUES (92,'https://three.test');
        CREATE TABLE history_visits(id INTEGER PRIMARY KEY,history_item INTEGER,visit_time REAL,title TEXT);
        INSERT INTO history_visits VALUES (102,92,1.5,'Third');
        CREATE TABLE cookies(name TEXT,value TEXT);
        INSERT INTO cookies VALUES ('language','private');
        CREATE VIEW moz_bookmarks AS SELECT value AS title FROM cookies;");
    let data = parse("History", &bytes).unwrap();
    let visits = data
        .records
        .iter()
        .filter(|r| r.summary.ends_with("visit"))
        .collect::<Vec<_>>();
    assert_eq!(visits.len(), 3);
    assert_eq!(visits[0].title, "First");
    assert_eq!(visits[0].times[0].1, "1970-01-01T00:00:00.000001000Z");
    assert_eq!(visits[1].times, visits[0].times);
    assert_eq!(visits[2].times[0].1, "2001-01-01T00:00:01.500000000Z");
    let wire = serde_json::to_string(&data).unwrap();
    assert!(!wire.contains("private"));
    assert!(wire.contains("language"));
    let ids = data.records.iter().map(|r| &r.id).collect::<BTreeSet<_>>();
    assert_eq!(ids.len(), data.records.len());
}
#[test]
fn browser_limits_are_visible_and_missing_tables_are_not_guessed() {
    let bytes=sqlite("CREATE TABLE urls(url TEXT); WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<2200) INSERT INTO urls SELECT printf('url-%d',i) FROM n;");
    let data = parse("History", &bytes).unwrap();
    assert!(data.truncated);
    assert_eq!(data.records.len(), 2048);
    assert!(parse(
        "other.db",
        &sqlite("CREATE VIEW urls AS SELECT 'made up' AS url;")
    )
    .is_err());
}
#[test]
fn preallocated_log_tail_is_not_a_failed_event() {
    let mut bytes = vec![0; 4096 + 2 * 65536];
    bytes[..8].copy_from_slice(b"ElfFile\0");
    put(&mut bytes, 24, 1);
    put(&mut bytes, 32, 128);
    bytes[36] = 1;
    bytes[38] = 3;
    bytes[41] = 16;
    bytes[42] = 1;
    let crc = crc32fast::hash(&bytes[..120]);
    put(&mut bytes, 124, crc);
    let page = &mut bytes[4096..];
    page[..8].copy_from_slice(b"ElfChnk\0");
    put(page, 40, 128);
    put(page, 48, 512);
    let crc = crc32fast::hash(&[&page[..120], &page[128..512]].concat());
    put(page, 124, crc);
    page[65536..].fill(0xaa);
    let view = parse("empty.evtx", &bytes).unwrap();
    assert_eq!(view.skipped, 0);
    assert!(view.records.is_empty());
    assert!(view.notes.iter().any(|s| s.contains("Unused space")));
    assert!(parse("bad.evtx", b"corrupt").is_err());
}
