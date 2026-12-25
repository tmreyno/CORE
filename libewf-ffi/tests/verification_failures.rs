use digest::Digest;
use libewf_ffi::{EwfCompression, EwfFormat, EwfReader, EwfWriter, EwfWriterConfig};
use std::path::{Path, PathBuf};

fn image(base: &Path, bad_md5: bool, bad_sha1: bool) -> PathBuf {
    let data: Vec<u8> = (0..32768 * 3).map(|n| (n % 251) as u8).collect();
    let mut writer = EwfWriter::create(
        base,
        EwfWriterConfig {
            format: EwfFormat::Encase6,
            media_size: Some(data.len() as u64),
            compression: EwfCompression::None,
            ..Default::default()
        },
    )
    .unwrap();
    writer.write_all(&data).unwrap();
    let md5 = if bad_md5 {
        "1".repeat(32)
    } else {
        hex::encode(md5::Md5::digest(&data))
    };
    let sha1 = if bad_sha1 {
        "2".repeat(40)
    } else {
        hex::encode(sha1::Sha1::digest(&data))
    };
    writer.set_md5_hash(&md5).unwrap();
    writer.set_sha1_hash(&sha1).unwrap();
    writer.close().unwrap();
    base.with_extension("E01")
}

fn reject(path: &Path, expected: &str) {
    let mut complete = false;
    let result = EwfReader::open(path)
        .and_then(|reader| reader.verify_media_hash("sha256", |n, t| complete |= n == t));
    let error = result.unwrap_err().to_string();
    assert!(error.contains(expected), "{error}");
    assert!(!complete);
}

#[test]
fn stored_references_are_checked_even_when_requesting_sha256() {
    let tmp = tempfile::tempdir().unwrap();
    for (name, wrong_md5, wrong_sha1) in [("MD5", true, false), ("SHA-1", false, true)] {
        reject(&image(&tmp.path().join(name), wrong_md5, wrong_sha1), name);
    }
}

#[test]
fn redundant_records_cannot_mask_corruption() {
    let tmp = tempfile::tempdir().unwrap();
    let path = image(&tmp.path().join("check"), false, false);
    let original = std::fs::read(&path).unwrap();
    let verify = || {
        EwfReader::open(&path)
            .unwrap()
            .verify_media_hash("sha256", |_, _| {})
    };
    assert!(verify().is_ok());
    for (section, offset, reason) in [
        ("table", 28, "chunk table"),
        ("hash", 0, "MD5"),
        ("sectors", 83, "stored chunk"),
    ] {
        let mut bytes = original.clone();
        let mut pos = 13;
        while !bytes[pos..].starts_with(format!("{section}\0").as_bytes()) {
            let next = u64::from_le_bytes(bytes[pos + 16..pos + 24].try_into().unwrap()) as usize;
            assert!(next > pos);
            pos = next;
        }
        let start = pos + 76;
        bytes[start + offset] ^= 1;
        if section == "hash" {
            let sum = adler2::adler32_slice(&bytes[start..start + 32]);
            bytes[start + 32..start + 36].copy_from_slice(&sum.to_le_bytes());
        }
        std::fs::write(&path, bytes).unwrap();
        reject(&path, reason);
    }
}

#[test]
fn changes_during_verification_invalidate_result() {
    let tmp = tempfile::tempdir().unwrap();
    let path = image(&tmp.path().join("live"), false, false);
    let reader = EwfReader::open(&path).unwrap();
    let mut changed = false;
    let mut complete = false;
    let result = reader.verify_media_hash("sha256", |n, t| {
        if !changed {
            let mut options = std::fs::OpenOptions::new();
            // The native reader can deny concurrent data writes on Windows.
            // Changing the timestamp only needs FILE_WRITE_ATTRIBUTES.
            #[cfg(windows)]
            std::os::windows::fs::OpenOptionsExt::access_mode(&mut options, 0x100);
            #[cfg(not(windows))]
            options.write(true);
            options
                .open(&path)
                .unwrap()
                .set_modified(std::time::UNIX_EPOCH)
                .unwrap();
            changed = true;
        }
        complete |= n == t;
    });
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("changed during verification"));
    assert!(!complete);
}
