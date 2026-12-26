use super::*;
use std::io::Write;

fn compound(streams: &[(&str, &[u8])]) -> Vec<u8> {
    let mut ole = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    for (path, bytes) in streams {
        ole.create_stream(path).unwrap().write_all(bytes).unwrap();
    }
    ole.into_inner().into_inner()
}

fn put(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn word_uses_piece_order_and_omits_field_codes_and_trailing_data() {
    let mut word = vec![0u8; 640];
    word[..4].copy_from_slice(&[0xec, 0xa5, 0xc1, 0]);
    put(&mut word, 24, 512);
    let snippet = b"check \x13hidden\x14field\x15 ";
    word[580..580 + snippet.len()].copy_from_slice(snippet);
    word[512..518].copy_from_slice(&[0x4c, 0x75, b'.', 0, b'Z', 0]);
    let mid = snippet.len() as u32;
    put(&mut word, 76, mid + 2);
    let mut clx = vec![0u8; 33];
    clx[0] = 2;
    put(&mut clx, 1, 28);
    put(&mut clx, 9, mid);
    put(&mut clx, 13, mid + 3);
    put(&mut clx, 19, 0x4000_0000 | (580 * 2));
    put(&mut clx, 27, 512);
    put(&mut word, 422, clx.len() as u32);
    let parse = |table: &[u8]| {
        extract(
            &compound(&[("/WordDocument", &word), ("/0Table", table)]),
            "doc",
        )
    };
    assert_eq!(parse(&clx), ("check field 界.".into(), "partial"));
    put(&mut clx, 27, 65432);
    assert_eq!(parse(&clx), (String::new(), FAILED));
}

fn biff(kind: u16, data: &[u8]) -> Vec<u8> {
    [
        kind.to_le_bytes().as_slice(),
        &(data.len() as u16).to_le_bytes(),
        data,
    ]
    .concat()
}

#[test]
fn excel_continued_string_changes_encoding_and_only_live_cells_are_indexed() {
    let mut book = biff(0x0809, &[0, 6, 5, 0]);
    let location = book.len() + 4;
    book.extend(biff(0x0085, &[0, 0, 0, 0, 0, 0, 1, 0, b'A']));
    book.extend(biff(0xfc, b"\x02\0\0\0\x02\0\0\0\x05\0\0stale\x03\0\0A"));
    book.extend(biff(0x3c, &[1, 0x4c, 0x75, b'B', 0]));
    book.extend(biff(0x0a, &[]));
    let start = book.len() as u32;
    put(&mut book, location, start);
    book.extend(biff(0x0809, &[0, 6, 0x10, 0]));
    let reference = book.len() + 10;
    book.extend(biff(0xfd, &[0, 0, 0, 0, 0, 0, 1, 0, 0, 0]));
    book.extend(biff(0x27e, &[0, 0, 0, 0, 0, 0, 170, 0, 0, 0]));
    book.extend(biff(0x0a, &[]));
    let parse = |data: &[u8]| extract(&compound(&[("/Workbook", data)]), "xls");
    assert_eq!(parse(&book), ("A界B\n42\n".into(), "partial"));
    assert_eq!(parse(&book[..book.len() - 1]).1, FAILED);
    put(&mut book, reference, 9);
    assert_eq!(parse(&book), (String::new(), FAILED));
}

fn ppt(kind: u16, data: &[u8]) -> Vec<u8> {
    [
        &[0, 0][..],
        &kind.to_le_bytes(),
        &(data.len() as u32).to_le_bytes(),
        data,
    ]
    .concat()
}

#[test]
fn powerpoint_uses_the_latest_revision_instead_of_scanning_all_records() {
    let mut doc = ppt(1000, &ppt(4080, &ppt(1011, &2u32.to_le_bytes())));
    let old = doc.len() as u32;
    doc.extend(ppt(1006, &ppt(4008, b"retired")));
    let mut previous = 0;
    for (id, offset) in [(1u32, old), (2, 0)] {
        let mut dir = if id == 1 { vec![0; 12] } else { vec![0; 8] };
        let count = (dir.len() as u32 - 4) / 4;
        put(&mut dir, 0, id | (count << 20));
        if id == 1 {
            put(&mut dir, 8, offset);
        } else {
            put(&mut dir, 4, doc.len() as u32);
            doc.extend(ppt(
                1006,
                &ppt(1036, &ppt(0xf00d, &ppt(4000, b"N\0e\0w\0"))),
            ));
        }
        let mut edit = vec![0; 28];
        put(&mut edit, 8, previous);
        put(&mut edit, 12, doc.len() as u32);
        put(&mut edit, 16, 1);
        doc.extend(ppt(6002, &dir));
        previous = doc.len() as u32;
        doc.extend(ppt(4085, &edit));
    }
    let mut user = vec![0; 20];
    put(&mut user, 4, 0xe391_c05f);
    put(&mut user, 8, previous);
    let data = compound(&[
        ("/Current User", &ppt(4086, &user)),
        ("/PowerPoint Document", &doc),
    ]);
    assert_eq!(extract(&data, "ppt"), ("New\n".into(), "partial"));
}

#[test]
fn encryption_markers_are_reported_instead_of_indexing_ciphertext() {
    let mut word = vec![0; 12];
    word[11] = 1;
    let mut book = biff(0x809, &[0, 6, 5, 0]);
    book.extend(biff(0x2f, b"password-protected"));
    let mut current = vec![0; 20];
    put(&mut current, 4, 0xf3d1_c4df);
    for (ext, data) in [
        ("doc", compound(&[("/WordDocument", &word)])),
        ("xls", compound(&[("/Workbook", &book)])),
        ("ppt", compound(&[("/Current User", &ppt(4086, &current))])),
        ("docx", compound(&[("/EncryptedPackage", b"secret")])),
    ] {
        assert_eq!(extract(&data, ext), (String::new(), "encrypted"));
    }
    assert_eq!(extract(b"corrupt", "doc"), (String::new(), FAILED));
}
