// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details

use super::*;
use crc32fast::hash;

fn set_u32(b: &mut [u8], at: usize, value: usize) {
    b[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
}

fn wide(b: &mut Vec<u8>, s: &str) {
    b.extend((s.encode_utf16().count() as u16).to_le_bytes());
    b.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
}

fn name(b: &mut Vec<u8>, s: &str) {
    b.extend(((b.len() + 4) as u32).to_le_bytes());
    b.extend([0; 4]);
    let hash = s
        .encode_utf16()
        .fold(0u16, |v, c| v.wrapping_mul(63).wrapping_add(c));
    b.extend(hash.to_le_bytes());
    wide(b, s);
    b.extend([0; 2]);
}

fn element(
    b: &mut Vec<u8>,
    key: &str,
    attr: Option<(&str, &str)>,
    children: impl FnOnce(&mut Vec<u8>),
) {
    b.push(if attr.is_some() { 0x41 } else { 1 });
    let at = b.len();
    b.extend([0; 4]);
    name(b, key);
    if let Some((k, v)) = attr {
        let list = b.len();
        b.extend([0; 4]);
        b.push(6);
        name(b, k);
        b.extend([5, 1]);
        wide(b, v);
        let size = b.len() - list - 4;
        set_u32(b, list, size);
    }
    b.push(2);
    children(b);
    b.push(4);
    let size = b.len() - at - 4;
    set_u32(b, at, size);
}

fn leaf(b: &mut Vec<u8>, key: &str, value: &str) {
    element(b, key, None, |b| {
        b.extend([5, 1]);
        wide(b, value);
    });
}

fn checksums(buf: &mut [u8]) {
    let file_crc = hash(&buf[..120]);
    set_u32(buf, 124, file_crc as usize);
    let page = &mut buf[HEADER..];
    let end = u32::from_le_bytes(page[48..52].try_into().unwrap()) as usize;
    let data_crc = hash(&page[512..end]);
    set_u32(page, 52, data_crc as usize);
    let header_crc = hash(&[&page[..120], &page[128..512]].concat());
    set_u32(page, 124, header_crc as usize);
}

// Write a minimal event with inline BinXML names, a high record number, and
// distinct creation and write times. No external or case data is needed.
const ID: u64 = 9_007_199_254_740_993;
pub(crate) fn fixture() -> Vec<u8> {
    let mut b = vec![0; HEADER];
    b[..8].copy_from_slice(b"ElfFile\0");
    b[24..32].copy_from_slice(&(ID + 1).to_le_bytes());
    set_u32(&mut b, 32, 128);
    b[36..44].copy_from_slice(&[2, 0, 3, 0, 0, 16, 1, 0]);
    let mut page = vec![0; 512];
    page[..8].copy_from_slice(b"ElfChnk\0");
    for at in [8, 16] {
        page[at..at + 8].copy_from_slice(&1u64.to_le_bytes());
    }
    for at in [24, 32] {
        page[at..at + 8].copy_from_slice(&ID.to_le_bytes());
    }
    set_u32(&mut page, 40, 128);
    set_u32(&mut page, 44, 512);
    page.extend([42, 42, 0, 0, 0, 0, 0, 0]);
    page.extend(ID.to_le_bytes());
    page.extend(133_654_123_987_654_321u64.to_le_bytes());
    page.extend([15, 1, 1, 0]);
    element(&mut page, "Event", None, |b| {
        element(b, "System", None, |b| {
            element(b, "Provider", Some(("Name", "Synthetic")), |_| {});
            leaf(b, "EventID", "4624");
            leaf(b, "EventRecordID", &ID.to_string());
            element(
                b,
                "TimeCreated",
                Some(("SystemTime", "2024-11-03T01:30:00.1234567-08:00")),
                |_| {},
            );
            leaf(b, "Channel", "Audit");
            leaf(b, "Computer", "TEST");
        });
    });
    page.push(0);
    while !(page.len() + 4).is_multiple_of(8) {
        page.push(0);
    }
    let end = page.len() + 4;
    set_u32(&mut page, 48, end);
    set_u32(&mut page, 516, end - 512);
    page.extend(((end - 512) as u32).to_le_bytes());
    page.resize(CHUNK, 0);
    b.extend(page);
    checksums(&mut b);
    b
}

fn inspect(b: &[u8]) -> Result<Metadata, String> {
    scan(
        b.len() as u64,
        |off, n| Ok(b[off as usize..off as usize + n].to_vec()),
        |_| {},
    )
}

#[test]
fn refuses_to_round_inline_timecreated_into_a_false_tie() {
    assert!(created_time("2024-11-03T01:30:00.1234567001-08:00", 4608).is_err());
    assert_eq!(
        created_time("2024-11-03T01:30:00.1234567000-08:00", 4608).unwrap(),
        created_time("2024-11-03T09:30:00.1234567Z", 4608).unwrap()
    );
}

#[test]
fn decodes_event_system_fields_and_preserves_precise_source_id_and_timestamps() {
    let bytes = fixture();
    let m = inspect(&bytes).unwrap();
    assert_eq!(m["evtx.status"], "parsed");
    assert_eq!(m["evtx.sample1.recordId"], ID.to_string());
    assert_eq!(m["evtx.sample1.systemRecordId"], ID.to_string());
    assert_eq!(m["evtx.sample1.eventId"], "4624");
    assert_eq!(m["evtx.sample1.writtenFiletime"], "133654123987654321");
    assert_eq!(
        m["evtx.sample1.createdUtc"],
        "2024-11-03T09:30:00.123456700Z"
    );
    assert_eq!(m["evtx.sample1.provider"], "Synthetic");
    assert_eq!(m["evtx.sample1.channel"], "Audit");
    assert_eq!(m["evtx.sample1.computer"], "TEST");
    assert_eq!(m["evtx.sample1.offset"], "4608");
    assert_eq!(m["evtx.recordCount"], "1");
    assert_eq!(m["evtx.sourceSha256"], hex::encode(Sha256::digest(&bytes)));
}

#[test]
fn rejects_bad_crcs_lengths_binxml_and_duplicate_physical_records() {
    let b = fixture();
    for at in [0, 124, HEADER + 124, HEADER + 536] {
        let mut broken = b.clone();
        broken[at] ^= 1;
        assert!(inspect(&broken).is_err());
    }
    let end = u32::from_le_bytes(b[HEADER + 48..HEADER + 52].try_into().unwrap()) as usize;
    for at in [44, 516, 536, end - 4] {
        let mut broken = b.clone();
        broken[HEADER + at] ^= 0xff;
        checksums(&mut broken);
        assert!(
            inspect(&broken).is_err(),
            "unexpectedly accepted damage at {at}"
        );
    }
    let mut repeated = b.clone();
    repeated.extend_from_slice(&b[HEADER..]);
    assert!(inspect(&repeated).is_err());
    assert!(inspect(&b[..b.len() - 1]).is_err());
}

#[test]
fn dirty_or_inconsistent_file_is_flagged_and_slack_is_excluded() {
    let mut b = fixture();
    b[120] = 1;
    b[42] = 2;
    let len = u32::from_le_bytes(b[HEADER + 516..HEADER + 520].try_into().unwrap()) as usize;
    b.copy_within(HEADER + 512..HEADER + 512 + len, HEADER + 512 + len);
    checksums(&mut b);
    let m = inspect(&b).unwrap();
    assert_eq!(m["evtx.status"], "partial");
    assert!(m["evtx.reason"].contains("dirty file"));
    assert!(m["evtx.reason"].contains("declared chunk"));
    assert_eq!(m["evtx.recordCount"], "1");
}

#[test]
fn oversized_or_unreadable_is_never_a_successful_empty_scan() {
    let m = scan(MAX_BYTES + 1, |_, _| panic!("must not read"), |_| {}).unwrap();
    assert_eq!(m["evtx.status"], "oversized");
    assert!(!m.contains_key("evtx.recordCount"));
    assert!(scan(
        (HEADER + CHUNK) as u64,
        |_, _| Err("read failure".into()),
        |_| {}
    )
    .is_err());
    assert!(scan((HEADER + CHUNK) as u64, |_, _| Ok(vec![]), |_| {}).is_err());
}

#[test]
fn missing_chunks_unchecked_crcs_and_stale_next_id_are_visible() {
    let mut b = fixture();
    b[24] ^= 1;
    checksums(&mut b);
    let summary = inspect(&b).unwrap();
    assert_eq!(summary["evtx.status"], "partial");
    assert!(summary["evtx.reason"].contains("next record ID"));
    b[120] = 4;
    assert!(inspect(&b).is_err());
    b[120] = 0;
    b[HEADER + 120] = 4;
    assert!(inspect(&b).is_err());
    b[HEADER..].fill(0);
    assert!(inspect(&b).is_err());
    assert!(inspect(&b[..HEADER]).is_err());
}
