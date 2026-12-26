//! All test bytes are synthetic. No external images are needed.
use super::*;
use ntfs::{Geometry, Run};

fn run(lcn: Option<u64>, count: u64) -> Run {
    Run { lcn, count }
}
fn table() -> Table {
    Table {
        geometry: Geometry {
            cluster: 512,
            clusters: 8,
            record_size: 1024,
            index_size: 4096,
            mft_start: 512,
        },
        volume: vec![1 << 2],
        slots: vec![0],
        nodes: (0..16).map(|_| None).collect(),
        mft_runs: vec![run(Some(1), 2), run(Some(5), 4)],
        inactive_hashes: HashMap::new(),
        mft_sha256: String::new(),
    }
}
fn file_stream(runs: Vec<Run>, size: u64) -> Stream {
    Stream {
        runs,
        initialized: size,
        size,
        ..Stream::default()
    }
}
fn name(parent: u64, parent_seq: u16, leaf: &str) -> Name {
    Name {
        parent,
        parent_seq,
        namespace: 1,
        name: leaf.to_owned(),
    }
}
fn disk() -> Result<Disk> {
    let mut f = tempfile::tempfile()?;
    for n in 0..9 {
        f.write_all(&[n; 512])?;
    }
    Ok(Disk {
        base: 512,
        length: 4096,
        input: Source::Raw(f),
    })
}

#[test]
fn reallocated_spans_cannot_become_an_export_or_full_digest() -> Result<()> {
    let t = table();
    let mut disk = disk()?;
    let tmp = tempfile::tempdir()?;
    let objects = tmp.path().join("objects");
    fs::create_dir(&objects)?;
    let node = Record::default();
    let s = file_stream(vec![run(Some(1), 3)], 1111);
    let v = stream(&t, &mut disk, tmp.path(), 27, &node, &s, "user")?;
    assert_eq!(v["status"], "partial");
    assert_eq!(v["available"], 599);
    assert!(v["sha256"].is_null());
    assert_eq!(v["pieces"][1]["kind"], "reallocated");
    assert!(v["pieces"][1]["sha256"].is_null());
    assert_eq!(v["pieces"][2]["logical"], 1024);
    assert_eq!(fs::read(objects.join(sha(&[2; 512])))?, vec![2; 512]);
    assert_eq!(fs::read(objects.join(sha(&[4; 87])))?, vec![4; 87]);
    let s = file_stream(vec![run(Some(2), 1)], 512);
    let v = stream(&t, &mut disk, tmp.path(), 28, &node, &s, "user")?;
    assert_eq!(v["status"], "reallocated");
    assert_eq!(v["available"], 0);
    assert!(v["sha256"].is_null());
    assert_eq!(fs::read_dir(objects)?.count(), 2);
    Ok(())
}

#[test]
fn sparse_and_uninitialized_ranges_hide_backing_bytes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    fs::create_dir(tmp.path().join("objects"))?;
    let mut s = file_stream(vec![run(Some(5), 1), run(None, 1), run(Some(1), 1)], 1220);
    s.flags = 0x8000;
    s.initialized = 1031;
    let expected = [vec![6; 512], vec![0; 512], vec![2; 7], vec![0; 189]].concat();
    let value = stream(
        &table(),
        &mut disk()?,
        tmp.path(),
        22,
        &Record::default(),
        &s,
        "user",
    )?;
    assert_eq!(value["status"], "candidate");
    assert_eq!(value["pieces"][1]["kind"], "sparse");
    assert_eq!(value["pieces"][3]["kind"], "uninitialized");
    assert_eq!(value["sha256"], sha(&expected));
    assert_eq!(
        fs::read(tmp.path().join("objects").join(sha(&expected)))?,
        expected
    );
    assert_eq!(tail(&table(), &s)?, Some((708, 316)));
    Ok(())
}

#[test]
fn unsupported_or_empty_attributes_never_create_a_payload() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut s = file_stream(vec![], 0);
    s.resident = Some(vec![]);
    for (flags, status) in [(0, "empty"), (0x4000, "unsupported"), (1, "unsupported")] {
        s.flags = flags;
        let value = stream(
            &table(),
            &mut disk()?,
            tmp.path(),
            22,
            &Record::default(),
            &s,
            "user",
        )?;
        assert_eq!(value["status"], status);
        assert_eq!(value["sha256"].is_null(), flags != 0);
    }
    assert_eq!(fs::read_dir(tmp.path())?.count(), 0);
    Ok(())
}

#[test]
fn ancestry_requires_the_correct_sequence_and_acyclic_safe_names() {
    let mut t = table();
    t.nodes[5] = Some(Record {
        sequence: 5,
        flags: 3,
        ..Default::default()
    });
    t.nodes[6] = Some(Record {
        sequence: 8,
        flags: 2,
        names: vec![name(5, 5, "dir")],
        ..Default::default()
    });
    assert_eq!(
        resolve(&t, 7, &name(6, 8, "leaf")),
        ("tentative", Some("dir/leaf".into()))
    );
    assert_eq!(resolve(&t, 7, &name(6, 7, "leaf")), ("stale", None));
    assert_eq!(resolve(&t, 7, &name(5, 5, "../leaf")), ("unsafe", None));
    assert_eq!(resolve(&t, 7, &name(7, 8, "leaf")), ("cycle", None));
    assert_eq!(resolve(&t, 7, &name(99, 8, "leaf")), ("missing", None));
}

#[test]
fn bitmap_and_physical_offsets_control_coverage() -> Result<()> {
    let t = table();
    assert_eq!(position(&t, 1)?, 5 * 512);
    assert!(position(&t, 3).is_err());
    assert!(plan(&t, 0, &file_stream(vec![run(Some(1), 1)], 512), true).is_err());
    assert!(plan(&t, 0, &file_stream(vec![run(Some(3), 1)], 513), false).is_err());
    assert_eq!(tail(&t, &file_stream(vec![run(None, 1)], 7))?, None);
    let mut disk = disk()?;
    assert_eq!(disk.read(4095, 1)?, vec![8]);
    assert!(disk.read(4095, 2).is_err());
    assert!(disk.read(u64::MAX, 2).is_err());
    Ok(())
}

#[test]
fn ledger_bytes_are_stable_with_desktop_json_features() -> Result<()> {
    let mut output = tempfile::tempfile()?;
    row(
        &mut output,
        json!({"seq":4,"pieces":[{"offset":77,"length":8}],"id":25}),
    )?;
    output.rewind()?;
    let mut bytes = String::new();
    output.read_to_string(&mut bytes)?;
    assert_eq!(
        bytes,
        "{\"id\":25,\"pieces\":[{\"length\":8,\"offset\":77}],\"seq\":4}\n"
    );
    Ok(())
}
