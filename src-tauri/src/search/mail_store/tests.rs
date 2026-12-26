use super::*;
use crate::common::{EvidenceSourceError, EvidenceSourceRef, EvidenceSourceResult};
use std::io::Write;

struct Fixture {
    bytes: Vec<u8>,
    // When set, bytes after 12 KiB are located at this absolute offset.
    tail: Option<u64>,
    archive: bool,
}

impl EvidenceByteSource for Fixture {
    fn source_ref(&self) -> EvidenceSourceRef {
        if self.archive {
            EvidenceSourceRef::VfsEntry {
                container_path: "fixture.zip".into(),
                entry_path: "fixture.pst".into(),
                container_type: Some("archive".into()),
            }
        } else {
            EvidenceSourceRef::LocalFile {
                path: "test".into(),
            }
        }
    }
    fn len(&self) -> EvidenceSourceResult<u64> {
        Ok(self.bytes.len() as u64 + self.tail.map_or(0, |n| n - 12288))
    }
    fn read_range(&self, offset: u64, size: usize) -> EvidenceSourceResult<Vec<u8>> {
        if size > 65536 {
            return Err(EvidenceSourceError::TooLarge {
                size: size as u64,
                max_size: 65536,
            });
        }
        let offset = match self.tail {
            Some(n) if offset >= n => offset - n + 12288,
            Some(_) if offset >= 12288 => {
                return Err(EvidenceSourceError::Io {
                    source_id: "fixture".into(),
                    message: "read unreferenced range".into(),
                })
            }
            _ => offset,
        } as usize;
        let mut bytes = vec![0; size];
        let limit = if self.tail.is_some() && offset < 12288 {
            12288
        } else {
            self.bytes.len()
        };
        let n = size.min(limit - offset);
        bytes[..n].copy_from_slice(&self.bytes[offset..offset + n]);
        Ok(bytes)
    }
}

fn fixture(bytes: Vec<u8>) -> Arc<dyn EvidenceByteSource> {
    Arc::new(Fixture {
        bytes,
        tail: None,
        archive: false,
    })
}

fn parse(data: Vec<u8>, ext: &str) -> (String, &'static str) {
    let len = data.len() as u64;
    extract(fixture(data), len, ext).unwrap()
}

fn inspect_data(data: Vec<u8>, ext: &str) -> Result<MailExamination, String> {
    inspect_source(fixture(data), ext)
}

#[test]
fn respects_non_streaming_archive_limit_and_propagates_io_failures() {
    let absent = Arc::new(crate::common::LocalFileByteSource::new(""));
    let archive = Arc::new(Fixture {
        bytes: vec![],
        tail: None,
        archive: true,
    });
    assert_eq!(
        extract(archive, (64 << 20) + 1, "pst").unwrap().1,
        "oversized"
    );
    assert!(extract(absent, 1, "ost").is_err());
    assert_eq!(parse(b"unrelated data".to_vec(), "msg").1, "unsupported");
    let ost = b"!BDN\0\0\0\0SO\x17\0\x13\0";
    assert_eq!(parse(ost.to_vec(), "ost").1, "unsupported");
}

#[test]
fn msg_reads_top_level_mapi_fields_and_skips_attachments() {
    let mut msg = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    msg.create_stream("/__properties_version1.0").unwrap();
    let subject: Vec<_> = "\u{1}\u{5}RE: café"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    msg.create_stream("/__substg1.0_0037001F")
        .unwrap()
        .write_all(&subject)
        .unwrap();
    msg.create_stream("/__substg1.0_1000001E")
        .unwrap()
        .write_all(b"plain \x96 body\0")
        .unwrap();
    msg.create_stream("/__substg1.0_10130102")
        .unwrap()
        .write_all(b"other HTML")
        .unwrap();
    msg.create_storage("/__attach_version1.0_#00000000")
        .unwrap();
    msg.create_stream("/__attach_version1.0_#00000000/__substg1.0_1000001E")
        .unwrap()
        .write_all(b"excluded")
        .unwrap();
    let (text, status) = parse(msg.into_inner().into_inner(), "msg");
    assert_eq!(status, "partial");
    assert_eq!(text.trim(), "RE: café\nplain – body");
}

#[test]
fn text_limit_is_a_utf8_boundary() {
    let mut text = "x".repeat(MAX_STREAM_TEXT_BYTES - 1);
    append_message(&mut text, |_| Some("🚲".into()));
    assert!(text.len() <= MAX_STREAM_TEXT_BYTES);
    assert!(!text.contains('\u{fffd}'));
}

fn put<const N: usize>(data: &mut [u8], offset: usize, value: [u8; N]) {
    data[offset..offset + N].copy_from_slice(&value);
}

fn checksum(data: &[u8]) -> [u8; 4] {
    let mut hash = crc32fast::Hasher::new_with_initial(!0);
    hash.update(data);
    (!hash.finalize()).to_le_bytes()
}

fn seal_page(page: &mut [u8], kind: u8, bid: u64, count: u8, width: u8) {
    put(page, 4056, [count, 0, count, 0, width, 0]);
    put(page, 4072, [kind, kind]);
    put(page, 4080, bid.to_le_bytes());
    let crc = checksum(&page[..4072]);
    put(page, 4076, crc);
}

// Tiny v36 store. One live normal message, a compressed property context,
// an external HTML body and unrelated data in the unallocated tail.
fn ost() -> Vec<u8> {
    let mut data = vec![0; 16384];
    put(&mut data, 0, *b"!BDN");
    put(&mut data, 8, *b"SO\x24\x00");
    put(&mut data, 184, 16384u64.to_le_bytes());
    put(&mut data, 216, 1u64.to_le_bytes());
    put(&mut data, 224, 4096u64.to_le_bytes());
    put(&mut data, 232, 2u64.to_le_bytes());
    put(&mut data, 240, 8192u64.to_le_bytes());
    data[512] = 0x80;
    let crc = checksum(&data[8..524]);
    put(&mut data, 524, crc);

    let nodes = &mut data[4096..8192];
    put(nodes, 0, 0x2004u64.to_le_bytes());
    put(nodes, 8, 4u64.to_le_bytes());
    put(nodes, 16, 10u64.to_le_bytes());
    seal_page(nodes, 0x81, 1, 1, 32);

    let mut pc = [0; 128];
    put(&mut pc, 0, [100, 0, 0xec, 0xbc, 32, 0, 0, 0]);
    put(&mut pc, 12, [0xb5, 2, 6, 0, 64, 0, 0, 0]);
    put(&mut pc, 20, [0x37, 0, 0x1f, 0, 96, 0, 0, 0]);
    put(&mut pc, 28, [0x13, 0x10, 2, 1, 0x3f, 0, 0, 0]);
    put(&mut pc, 36, *b"N\0e\0w\0s\0");
    put(&mut pc, 100, [3, 0, 0, 0, 12, 0, 20, 0, 36, 0, 44, 0]);
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(&pc).unwrap();
    let compressed = encoder.finish().unwrap();

    let mut subs = [0; 56];
    put(&mut subs, 0, [2, 0, 2, 0]);
    put(&mut subs, 8, 0x3fu32.to_le_bytes());
    put(&mut subs, 16, 12u64.to_le_bytes());
    put(&mut subs, 32, 0x805u32.to_le_bytes());
    put(&mut subs, 40, 16u64.to_le_bytes());
    // A separate attachment property context, with inline binary contents.
    let mut att = [0; 128];
    put(&mut att, 0, [100, 0, 0xec, 0xbc, 32, 0, 0, 0]);
    put(&mut att, 12, [0xb5, 2, 6, 0, 64, 0, 0, 0]);
    put(&mut att, 20, [1, 0x37, 2, 1, 160, 0, 0, 0]);
    put(&mut att, 28, [7, 0x37, 0x1e, 0, 96, 0, 0, 0]);
    put(&mut att, 36, [14, 0x37, 0x1e, 0, 128, 0, 0, 0]);
    put(&mut att, 44, *b"alpha.txttext/plainnotes");
    put(
        &mut att,
        100,
        [5, 0, 0, 0, 12, 0, 20, 0, 44, 0, 53, 0, 63, 0, 68, 0],
    );
    let body = b"<p>Travel itinerary</p>";
    for (i, (bid, bytes, expanded)) in [
        (4u64, compressed.as_slice(), pc.len()),
        (10, &subs[..], subs.len()),
        (12, &body[..], body.len()),
        (16, &att[..], att.len()),
    ]
    .into_iter()
    .enumerate()
    {
        let offset = 12288 + 512 * i;
        let stored = (bytes.len() as u16).to_le_bytes();
        let expanded = (expanded as u16).to_le_bytes();
        let row = &mut data[8192 + i * 24..];
        put(row, 0, bid.to_le_bytes());
        put(row, 8, (offset as u64).to_le_bytes());
        put(row, 16, stored);
        put(row, 18, expanded);
        data[offset..offset + bytes.len()].copy_from_slice(bytes);
        let trailer = &mut data[offset + 512 - 24..];
        put(trailer, 0, stored);
        put(trailer, 4, checksum(bytes));
        put(trailer, 8, bid.to_le_bytes());
        put(trailer, 18, expanded);
    }
    seal_page(&mut data[8192..12288], 0x80, 2, 4, 24);
    put(&mut data, 16000, *b"stale text");
    data
}

#[test]
fn compressed_ost_only_indexes_referenced_message_fields() {
    let (text, status) = parse(ost(), "ost");
    assert_eq!(status, "partial");
    assert_eq!(text.trim(), "News\nTravel itinerary");
}

#[test]
fn invalid_pages_and_blocks_do_not_contribute_text() {
    let mut data = ost();
    data[4096] ^= 1;
    assert_eq!(parse(data, "ost"), (String::new(), "failed"));
    let mut data = ost();
    data[13312] ^= 1;
    let (text, status) = parse(data, "ost");
    assert_eq!(status, "partial");
    assert_eq!(text.trim(), "News");
    let mut data = ost();
    data.truncate(12288);
    assert_eq!(parse(data, "ost"), (String::new(), "failed"));
}

#[test]
fn review_keeps_live_outlook_node_subject_and_body_together() {
    let view = inspect_data(ost(), "ost").unwrap();
    assert!(!view.truncated);
    assert_eq!(view.messages.len(), 1);
    let message = &view.messages[0];
    assert_eq!(message.id, "mapi-00002004");
    assert_eq!(message.subject, "News");
    assert_eq!(message.body, "Travel itinerary");
    assert_eq!(message.attachments.len(), 1);
    let attachment = &message.attachments[0];
    assert_eq!(attachment.name, "alpha.txt");
    assert_eq!(attachment.mime, "text/plain");
    assert_eq!(attachment.size, Some(5));
    assert_eq!(attachment.preview.as_deref(), Some("notes"));
    let mut damaged = ost();
    damaged[4096] ^= 1;
    assert!(inspect_data(damaged, "ost").is_err());
}

#[test]
fn msg_examination_reports_separate_text_attachment_and_timestamp() {
    let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    let mut props = [0; 48];
    put(&mut props, 32, [0x40, 0, 0x39, 0]);
    put(&mut props, 40, 116_444_736_000_000_000i64.to_le_bytes());
    file.create_stream("/__properties_version1.0")
        .unwrap()
        .write_all(&props)
        .unwrap();
    file.create_stream("/__substg1.0_1000001E")
        .unwrap()
        .write_all(b"Main body")
        .unwrap();
    let dir = "/__attach_version1.0_#00000000";
    file.create_storage(dir).unwrap();
    file.create_stream(format!("{dir}/__substg1.0_3707001E"))
        .unwrap()
        .write_all(b"note.txt\0")
        .unwrap();
    file.create_stream(format!("{dir}/__substg1.0_37010102"))
        .unwrap()
        .write_all(b"attachment text")
        .unwrap();
    let raw = file.into_inner().into_inner();
    assert_eq!(parse(raw.clone(), "msg").0.trim(), "Main body");
    let view = inspect_data(raw, "msg").unwrap();
    let message = &view.messages[0];
    assert_eq!(message.sent.as_deref(), Some("1970-01-01T00:00:00Z"));
    let att = &message.attachments[0];
    assert_eq!(att.name, "note.txt");
    assert_eq!(att.size, Some(15));
    assert_eq!(att.preview.as_deref(), Some("attachment text"));
}

#[test]
fn mime_review_preserves_duplicate_subjects_and_only_previews_small_text() {
    let raw=b"From alpha@example.org 10:00\nSubject: Budget\nFrom: Alex <alpha@example.org>\nTo: S <sam@example.org>\nCc: admin@example.org\n\nFirst body\nFrom beta@example.org 11:00\nSubject: Budget\nFrom: beta@example.org\nContent-Type: multipart/mixed; boundary=x\n\n--x\nContent-Type: text/plain\n\nSecond body\n--x\nContent-Type: text/plain\nContent-Disposition: attachment; filename=sample.txt\n\nplain text\n--x\nContent-Type: application/octet-stream\nContent-Disposition: attachment; filename=image.bin\n\nno preview\n--x--\n";
    let review = inspect_data(raw.to_vec(), "mbox").unwrap();
    assert_eq!(review.messages.len(), 2);
    let first = &review.messages[0];
    let second = &review.messages[1];
    assert_ne!(first.id, second.id);
    assert_eq!(first.subject, second.subject);
    assert_eq!(first.to, "S <sam@example.org>");
    assert_eq!(first.cc, "admin@example.org");
    assert!(first.body.contains("First body"));
    assert_eq!(second.body, "Second body");
    assert_eq!(second.attachments[0].preview.as_deref(), Some("plain text"));
    assert!(second.attachments[1].preview.is_none());
}

#[test]
fn review_budget_clips_text_and_reports_incomplete_results() {
    let mut view = MailExamination::default();
    for id in 0..32 {
        view.push(Message {
            id: id.to_string(),
            body: "x".repeat(MAX_TEXT + 12),
            ..Default::default()
        });
        if view.full() {
            break;
        }
    }
    assert!(view.truncated);
    assert!(view.messages.len() < 32);
    assert!(view.messages[0].truncated);
    assert_eq!(view.messages[0].body.len(), MAX_TEXT);
}

#[test]
fn large_ost_seeks_over_gaps_and_follows_a_branch_to_the_correct_block_page() {
    let tail = 1u64 << 32;
    let mut bytes = ost();
    bytes.extend_from_slice(&[0; 4096]);
    // Move all data blocks and the BBT leaf above the 32-bit boundary.
    bytes.copy_within(8192..12288, 16384);
    let leaf = &mut bytes[16384..];
    for i in 0..4 {
        put(leaf, i * 24 + 8, (tail + 512 * i as u64).to_le_bytes());
    }
    seal_page(leaf, 0x80, 3, 4, 24);
    let branch = &mut bytes[8192..12288];
    branch.fill(0);
    put(branch, 0, 4u64.to_le_bytes());
    put(branch, 8, 3u64.to_le_bytes());
    put(branch, 16, (tail + 4096).to_le_bytes());
    // A second branch points into an unreadable hole. No live node
    // references it, so neither the indexer nor the viewer needs it.
    put(branch, 24, 32u64.to_le_bytes());
    put(branch, 32, 5u64.to_le_bytes());
    put(branch, 40, (tail / 2).to_le_bytes());
    seal_page(branch, 0x80, 2, 2, 24);
    branch[4061] = 1;
    let crc = checksum(&branch[..4072]);
    put(branch, 4076, crc);
    put(&mut bytes, 184, (tail + 8192).to_le_bytes());
    let crc = checksum(&bytes[8..524]);
    put(&mut bytes, 524, crc);
    let source = Arc::new(Fixture {
        bytes,
        tail: Some(tail),
        archive: false,
    });
    let (text, status) = extract(source.clone(), source.len().unwrap(), "ost").unwrap();
    assert_eq!(status, "partial");
    assert_eq!(text.trim(), "News\nTravel itinerary");
    let view = inspect_source(source, "ost").unwrap();
    assert_eq!(
        view.messages[0].attachments[0].preview.as_deref(),
        Some("notes")
    );
}

#[test]
fn mbox_crosses_cache_boundary_and_continues_after_large_message() {
    let mut raw = b"From alpha@example.org\nSubject: Alpha\n\n".to_vec();
    raw.resize(11 * 1024 * 1024 - 3, b'x');
    raw.push(b'\n');
    raw.extend_from_slice(b"From beta@example.org\n");
    let offset = raw.len();
    raw.extend_from_slice(b"Subject: Beta\nTo: archive@example.org\n\nEnd of mailbox\n");
    let (text, status) = parse(raw.clone(), "mbox");
    assert_eq!(status, "partial");
    assert!(text.contains("Alpha"));
    assert!(text.contains("Beta"));
    assert!(text.contains("archive@example.org"));
    assert!(text.contains("End of mailbox"));
    let view = inspect_data(raw, "mbox").unwrap();
    assert!(view.truncated);
    assert_eq!(view.messages.len(), 2);
    assert!(view.messages[0].truncated);
    assert_eq!(view.messages[1].id, format!("mime-{offset:x}"));
    assert_eq!(view.messages[1].subject, "Beta");
    assert_eq!(view.messages[1].body, "End of mailbox");
}

#[test]
fn outlook_data_tree_joins_live_fragments_and_rejects_damaged_bodies() {
    let mut bytes = ost();
    // Redirect the existing external HTML property to an XXBLOCK. Its only
    // XBLOCK references the original body and one additional data block.
    let sub = &mut bytes[12800..13312];
    put(sub, 16, 30u64.to_le_bytes());
    let crc = checksum(&sub[..56]);
    put(sub, 492, crc);
    let suffix = b"<p>Follow-up appointment</p>";
    let total = (b"<p>Travel itinerary</p>".len() + suffix.len()) as u32;
    let mut x = [0u8; 24];
    put(&mut x, 0, [1, 1, 2, 0]);
    put(&mut x, 4, total.to_le_bytes());
    put(&mut x, 8, 12u64.to_le_bytes());
    put(&mut x, 16, 20u64.to_le_bytes());
    let mut xx = [0u8; 16];
    put(&mut xx, 0, [1, 2, 1, 0]);
    put(&mut xx, 4, total.to_le_bytes());
    put(&mut xx, 8, 26u64.to_le_bytes());
    for (i, (bid, block)) in [(20u64, &suffix[..]), (26, &x[..]), (30, &xx[..])]
        .into_iter()
        .enumerate()
    {
        let offset = 14336 + i * 512;
        let len = (block.len() as u16).to_le_bytes();
        let row = &mut bytes[8192 + (i + 4) * 24..];
        put(row, 0, bid.to_le_bytes());
        put(row, 8, (offset as u64).to_le_bytes());
        put(row, 16, len);
        put(row, 18, len);
        bytes[offset..offset + block.len()].copy_from_slice(block);
        let trailer = &mut bytes[offset + 488..];
        put(trailer, 0, len);
        put(trailer, 4, checksum(block));
        put(trailer, 8, bid.to_le_bytes());
        put(trailer, 18, len);
    }
    seal_page(&mut bytes[8192..12288], 0x80, 2, 7, 24);
    let (text, _) = parse(bytes.clone(), "ost");
    assert!(text.contains("Travel itinerary"));
    assert!(text.contains("Follow-up appointment"));
    let view = inspect_data(bytes.clone(), "ost").unwrap();
    assert!(view.messages[0].body.contains("Follow-up appointment"));
    assert!(!view.messages[0].truncated);
    bytes[14336] ^= 1;
    let (text, _) = parse(bytes.clone(), "ost");
    assert_eq!(text.trim(), "News");
    let view = inspect_data(bytes, "ost").unwrap();
    assert!(view.messages[0].body.is_empty());
    assert!(view.messages[0].truncated);
}
