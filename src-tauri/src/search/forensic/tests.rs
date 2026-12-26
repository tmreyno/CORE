use super::*;

#[test]
fn framed_prefetch_strings_exclude_trailing_data() {
    let mut pf = vec![0; 156];
    let path: Vec<_> = r"\DEVICE\BOOT\MARKER.DLL"
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    pf[4..8].copy_from_slice(b"SCCA");
    pf[16..20].copy_from_slice(b"A\0B\0");
    for (pos, value) in [
        (0, 23_u32),
        (12, 156 + path.len() as u32),
        (100, 156),
        (104, path.len() as u32),
    ] {
        pf[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
    }
    pf.extend(path);
    pf.extend(b"X\0Y\0");
    assert_eq!(
        extract(&pf, "pf"),
        ("AB\n\\DEVICE\\BOOT\\MARKER.DLL".into(), "forensic")
    );
    pf[104..108].fill(0xff);
    assert_eq!(extract(&pf, "pf").1, "failed");
    assert_eq!(extract(b"MAM\x04", "pf").1, "unsupported");
}

#[test]
fn only_declared_shortcut_strings_are_searchable() {
    let mut link = b"\x4c\0\0\0\x01\x14\x02\0\0\0\0\0\xc0\0\0\0\0\0\0\x46".to_vec();
    link.resize(76, 0);
    link[20] = 0x88;
    link.extend(b"\x03\0D\0O\0C\0\0\0\0\0slack");
    assert_eq!(extract(&link, "lnk"), ("DOC\n".into(), "forensic"));
    assert_eq!(extract(&link[..80], "lnk").1, FAILED);
    let mut body = b"collection".to_vec();
    body.extend(&link);
    assert_eq!(extract(&body, "customdestinations-ms").0.trim(), "DOC");
    assert_eq!(extract(b"invalid", "evtx").1, FAILED);
}

#[test]
fn history_reads_real_columns_and_excludes_views_and_secrets() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let conn = rusqlite::Connection::open(file.path()).unwrap();
    conn.execute_batch(
        "CREATE TABLE urls(url TEXT,title TEXT);
        INSERT INTO urls VALUES('https://example.org','Case study');
        CREATE TABLE cookies(name TEXT,value TEXT);
        INSERT INTO cookies VALUES('locale','private');
        CREATE VIEW moz_places AS SELECT value AS url FROM cookies;",
    )
    .unwrap();
    drop(conn);
    let data = std::fs::read(file.path()).unwrap();
    assert!(supports("History", ""));
    let (text, status) = extract(&data, "");
    assert_eq!(status, "forensic");
    assert!(text.contains("Case study") && text.contains("locale"));
    assert!(!text.contains("private"));
    assert_eq!(extract(b"not SQLite", "db").1, "unsupported");
}

#[test]
fn shell_managed_jump_lists_have_no_embedded_text() {
    for category in [1, 2] {
        let mut data: Vec<_> = [2u32, 1, 0, 1, category, 0xbabffbab]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        assert_eq!(extract(&data, "customdestinations-ms").1, "empty_text");
        data.pop();
        assert_eq!(extract(&data, "customdestinations-ms").1, "failed");
    }
}
