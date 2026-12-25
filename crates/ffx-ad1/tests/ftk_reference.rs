//! Exercise a portable AD1 fixture by default or a separately acquired FTK image.
//! Set FTK_AD1_REFERENCE to a first segment with its original .ad1.txt, then
//! cargo test -p ffx-ad1 --test ftk_reference -- --nocapture
//! Sources used during development:
//! https://github.com/pcbje/pyad1/tree/master/test_data (text-and-pictures.ad1)
//! https://github.com/abrignoni/ewfprobe/tree/main/tests/fixtures/ad1 (lean-src-c0-1mb.ad1)
use ffx_ad1::{get_container_status_v2, verify_against_log, verify_embedded, VerifyStatus};

// One v4 file "a" containing "abc", with both embedded digests.
// Expected acquisition values were computed separately using Python hashlib
// over header, footer, item, metadata, then the binary digest of "abc".
fn reference(dir: &std::path::Path) -> String {
    let mut bytes = vec![0u8; 512 + 292];
    bytes[..15].copy_from_slice(b"ADSEGMENTEDFILE");
    bytes[24] = 1;
    bytes[28] = 1;
    bytes[34] = 1;
    bytes[41] = 2;
    let data = &mut bytes[512..];
    data[..14].copy_from_slice(b"ADLOGICALIMAGE");
    data[16] = 4;
    data[20] = 1;
    data[26] = 1;
    data[36] = 92;
    data[60..68].copy_from_slice(&260u64.to_le_bytes());
    data[108] = 184;
    data[116] = 149;
    data[124] = 3;
    data[136] = 1;
    data[140] = b'a';
    data[149] = 1;
    data[157] = 173;
    data[165] = 184;
    data[173..184].copy_from_slice(&[120, 156, 75, 76, 74, 6, 0, 2, 77, 1, 39]);
    for (offset, next, key, value) in [
        (184, 220u64, 0x5001u32, "900150983cd24fb0d6963f7d28e17f72"),
        (220, 0, 0x5002, "a9993e364706816aba3e25717850c26c9cd0d89d"),
    ] {
        let digest = hex::decode(value).unwrap();
        let record = &mut data[offset..offset + 20 + digest.len()];
        record[..8].copy_from_slice(&next.to_le_bytes());
        record[8] = 1;
        record[12..16].copy_from_slice(&key.to_le_bytes());
        record[16] = digest.len() as u8;
        record[20..].copy_from_slice(&digest);
    }
    data[260..268].copy_from_slice(b"ATTRGUID");
    data[276..284].copy_from_slice(b"LOCSGUID");
    let path = dir.join("sample.ad1");
    std::fs::write(&path, bytes).unwrap();
    std::fs::write(
        dir.join("sample.ad1.txt"),
        concat!(
            "[Computed Hashes]\n",
            " MD5 checksum: 7f857f72ad603118ff79990d9ad7ace8\n",
            " SHA1 checksum: 02ff273b555aeff3962a40f124738657047ef9a4\n",
        ),
    )
    .unwrap();
    path.to_str().unwrap().to_owned()
}

#[test]
fn acquisition_and_embedded_digests_match_ftk() {
    let dir = tempfile::tempdir().unwrap();
    let path = std::env::var("FTK_AD1_REFERENCE").unwrap_or_else(|_| reference(dir.path()));
    let status = get_container_status_v2(&path).unwrap();
    assert!(status.is_complete, "{}", status.status_message);
    println!("{}", status.status_message);
    for algorithm in ["MD5", "SHA-1"] {
        let result = verify_against_log(&path, algorithm).unwrap();
        assert_eq!(result.status, VerifyStatus::Ok, "{result:?}");
        println!("{algorithm} matches {}", result.stored.unwrap());
    }
    let files = verify_embedded(&path).unwrap();
    assert_eq!(files.unreadable, 0, "{files:?}");
    assert_eq!(files.mismatched, 0, "{files:?}");
    assert!(files.matched > 0, "no embedded hashes checked");
    println!("{files:?}");
}
