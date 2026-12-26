use super::*;

#[test]
fn rebuild_from_scan() {
    if let Some(dir) = std::env::var_os("CORE_TIMELINE_TEST_SCAN") {
        let dir = std::path::PathBuf::from(dir);
        let segments: Vec<String> =
            serde_json::from_reader(File::open(dir.join("segments")).unwrap()).unwrap();
        let receipt = scan::Receipt {
            segments,
            count: std::env::var("CORE_TIMELINE_COUNT")
                .unwrap()
                .parse()
                .unwrap(),
            digest: std::env::var("CORE_TIMELINE_SCAN_SHA256").unwrap(),
        };
        index(&dir, &receipt, &dir.with_file_name("timeline.db")).unwrap();
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let receipt = mixed_scan(root);
    let db = root.join("timeline.db");
    index(root, &receipt, &db).unwrap();
    let conn = Connection::open(&db).unwrap();
    let counts: (i64, i64) = conn
        .query_row("SELECT sources, observations FROM manifest", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap();
    assert_eq!(counts, (4, 15)); // 12 NTFS fields, 2 EVTX times, 1 visit
    let check = |kind: &str| -> (i64, String) {
        conn.query_row(
            "SELECT ticks,record FROM events WHERE kind=?",
            [kind],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
    };
    assert_eq!(
        check("evtx.written"),
        (
            133_654_123_987_654_321,
            "offset=4608 record=9007199254740993".into()
        )
    );
    assert_eq!(check("evtx.created").0 % 10_000_000, 1_234_567);
    assert_eq!(
        check("firefox.visit"),
        (
            116_444_736_000_000_010,
            "moz_historyvisits.id=5/visit_date".into()
        )
    );
}

// Reproduce the scanner's private numbered files and receipt from synthetic
// inputs. Exercise the same EVTX and SQLite decoders used for evidence.
fn mixed_scan(root: &Path) -> scan::Receipt {
    let mut receipt = fixture(root);
    std::fs::write(root.join("3"), super::super::evtx::decode::fixture()).unwrap();
    let db = Connection::open(root.join("4")).unwrap();
    db.execute_batch(
        "CREATE TABLE moz_places(id INTEGER PRIMARY KEY,url TEXT);
         CREATE TABLE moz_historyvisits(id INTEGER PRIMARY KEY,place_id INTEGER,visit_date INTEGER);
         INSERT INTO moz_places VALUES(1,'https://example.test/');
         INSERT INTO moz_historyvisits VALUES(5,1,1);",
    )
    .unwrap();
    drop(db);
    let mut bytes = std::fs::read(root.join("sources")).unwrap();
    for (family, name) in [("evtx", "Audit.evtx"), ("sqlite", "places.sqlite")] {
        receipt.count += 1;
        let source = scan::Source {
            path: format!("/Partition2_NTFS/{name}"),
            parent: 5,
            mft: 40 + receipt.count as u64,
            seq: 1,
            si: None,
            name: None,
            family: family.into(),
            digest: hash(&root.join(receipt.count.to_string())).unwrap(),
            sidecars: vec![],
        };
        serde_json::to_writer(&mut bytes, &source).unwrap();
        bytes.push(b'\n');
    }
    std::fs::write(root.join("sources"), &bytes).unwrap();
    receipt.digest = hex::encode(Sha256::digest(&bytes));
    receipt
}

#[test]
fn rejects_unlisted_sidecars_and_inventory_byte_changes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let receipt = mixed_scan(root);
    let dest = root.join("timeline.db");
    for suffix in ["-wal", "-journal"] {
        let extra = root.join(format!("4{suffix}"));
        std::fs::write(&extra, b"unlisted sidecar").unwrap();
        assert!(index(root, &receipt, &dest).is_err());
        assert!(!dest.exists());
        std::fs::remove_file(extra).unwrap();
    }
    let path = root.join("sources");
    let mut data = std::fs::read(&path).unwrap();
    assert_eq!(data.pop(), Some(b'\n'));
    std::fs::write(&path, data).unwrap();
    assert!(index(root, &receipt, &dest).is_err());
    assert!(!dest.exists());
}

fn fixture(dir: &Path) -> scan::Receipt {
    let tick = |s: &str| {
        let d = chrono::DateTime::parse_from_rfc3339(s).unwrap();
        ((d.timestamp() + 11_644_473_600) * 10_000_000) as u64
    };
    let a = tick("2024-11-03T01:30:00-04:00");
    let b = tick("2024-11-03T01:30:00-05:00");
    let mut source = scan::Source {
        path: "/Partition2_NTFS/a,\"\r\nb".into(),
        parent: 5,
        mft: 40,
        seq: 7,
        si: Some([a + 2, a + 1, a + 1, b]),
        name: Some([a + 2, a + 1, 0, u64::MAX]),
        family: String::new(),
        digest: String::new(),
        sidecars: vec![],
    };
    let mut bytes = serde_json::to_vec(&source).unwrap();
    bytes.push(b'\n');
    source.path = "/Partition2_NTFS/link".into();
    bytes.extend(serde_json::to_vec(&source).unwrap());
    bytes.push(b'\n');
    std::fs::write(dir.join("sources"), &bytes).unwrap();
    scan::Receipt {
        digest: hex::encode(Sha256::digest(&bytes)),
        count: 2,
        segments: vec!["0".repeat(64)],
    }
}

#[test]
fn reopening_keeps_simultaneous_fields_links_dst_and_exact_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let receipt = fixture(root);
    let db = root.join("test.db");
    index(root, &receipt, &db).unwrap();
    let sha = hash(&db).unwrap();
    let export = |name: &str, args: &[&str]| {
        let dest = root.join(name);
        export::write(
            &db,
            &sha,
            &dest,
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
        .unwrap();
        std::fs::read_to_string(&dest).unwrap()
    };
    let zone = ["--zone", "America/New_York"];
    let doc: serde_json::Value = serde_json::from_str(&export("all.json", &zone)).unwrap();
    let rows = doc["events"].as_array().unwrap();
    assert_eq!(rows.len(), 12);
    assert_eq!(rows[0]["utc"], "2024-11-03T05:30:00.000000100Z");
    assert!(rows[0]["local"]
        .as_str()
        .unwrap()
        .starts_with("2024-11-03T01:30:00.000000100-04:00"));
    assert!(rows[11]["local"]
        .as_str()
        .unwrap()
        .starts_with("2024-11-03T01:30:00.000000000-05:00"));
    assert_eq!(rows[0]["modified_before_creation"], true);
    assert!(rows[0]["caveats"].as_str().unwrap().contains("Unavailable"));
    let slice = [
        "--start",
        "2024-11-03T01:30:00.0000001-04:00",
        "--end",
        "2024-11-03T05:30:00.0000002Z",
    ];
    let csv = export("slice.csv", &slice);
    let read = csv::Reader::from_reader(csv.as_bytes())
        .records()
        .collect::<std::result::Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(read.len(), 6);
    assert_eq!(&read[0][7], "/Partition2_NTFS/a,\"\r\nb");
    let tied: serde_json::Value = serde_json::from_str(&export(
        "tie.report.json",
        &["--anchor", "2", "--radius-ms", "0"],
    ))
    .unwrap();
    assert_eq!(tied["selected_count"], 6);
    assert_eq!(tied["same_entry_neighbors"], 2);
    assert_eq!(tied["time_only_neighbors"], 3);
    let empty = export("empty.csv", &["--kind", "absent"]);
    assert_eq!(empty.lines().count(), 1);
    assert_eq!(hash(&db).unwrap(), sha);
}

#[test]
fn reject_unrepresentable_or_ambiguous_filters_and_modified_index() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let db = root.join("test.db");
    let dest = root.join("out.json");
    index(root, &fixture(root), &db).unwrap();
    let sha = hash(&db).unwrap();
    for (flag, s) in [
        ("--start", "2024-11-03T01:00:00"),
        ("--start", "2024-01-01T00:00:00.0000000001Z"),
        ("--zone", "invalid/zone"),
        ("--anchor", "2"),
        ("--radius-ms", "0"),
    ] {
        assert!(export::write(&db, &sha, &dest, &[flag.into(), s.into()]).is_err());
        assert!(!dest.exists());
    }
    let c = Connection::open(&db).unwrap();
    c.execute("UPDATE events SET ticks=ticks+1 WHERE id=1", [])
        .unwrap();
    drop(c);
    assert!(export::write(&db, &sha, &dest, &[]).is_err());
    assert!(!dest.exists());
}

#[test]
fn damaged_staging_and_interrupted_publication_fail_closed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let dest = root.join("index");
    let mut receipt = fixture(root);
    receipt.count += 1;
    assert!(index(root, &receipt, &dest).is_err());
    assert!(!dest.exists());
    receipt.count -= 1;
    receipt.digest = "0".repeat(64);
    assert!(index(root, &receipt, &dest).is_err());
    assert!(!dest.exists());
    assert!(publish(&dest, |f| {
        use std::io::Write;
        f.write_all(b"partial")?;
        std::fs::write(f.path().with_extension("journal"), b"incomplete")?;
        Err(std::io::Error::from(std::io::ErrorKind::Interrupted).into())
    })
    .is_err());
    assert!(!dest.exists());
    assert_eq!(std::fs::read_dir(root).unwrap().count(), 1); // fixture only
    std::fs::write(&dest, b"keep").unwrap();
    assert!(publish(&dest, |_| panic!("overwriting existing file")).is_err());
    assert_eq!(std::fs::read(&dest).unwrap(), b"keep");
}
