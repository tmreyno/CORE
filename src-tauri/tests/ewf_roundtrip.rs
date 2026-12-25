// Verify interoperability between the native acquisition writer and Rust reader.
// Cargo exposes the app's static libbz2 to libewf. Link its Rust error callback too.
use bzip2 as _;
use ffx_common::hash::compute_hash_str;
use libewf_ffi::{EwfCompression, EwfFormat, EwfWriter, EwfWriterConfig};

#[test]
fn native_e01_roundtrip_hashes_only_media_bytes() {
    // Two full chunks followed by a single sector. Padding must never enter a digest.
    let data: Vec<u8> = (0..(2 * 32768 + 512)).map(|i| (i % 251) as u8).collect();
    for compression in [EwfCompression::None, EwfCompression::Fast] {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("test image");
        let config = EwfWriterConfig {
            format: EwfFormat::Encase6,
            compression,
            media_size: Some(data.len() as u64),
            ..Default::default()
        };
        {
            let mut writer = EwfWriter::create(&base, config).unwrap();
            writer.write_all(&data).unwrap();
            writer.finalize().unwrap();
        }

        let image = base.with_extension("E01");
        let mut reader = ffx_ewf::EwfHandle::open(image.to_str().unwrap()).unwrap();
        assert_eq!(reader.read_at(0, data.len()).unwrap(), data);
        assert_eq!(reader.read_at(65536, 32768).unwrap(), data[65536..]);
        assert_eq!(reader.read_at(32760, 24).unwrap(), data[32760..32784]);
        assert_eq!(
            reader.read_chunks_batch(1, usize::MAX).unwrap().concat(),
            data[32768..]
        );
        assert!(reader.read_sector(u64::MAX).is_err());
        assert!(reader.read_sectors(0, u64::MAX).is_err());
        assert!(reader.read_chunks_batch(usize::MAX, 1).unwrap().is_empty());
        for algorithm in [
            "MD5", "SHA-1", "SHA-256", "SHA-512", "blake2b", "blake3", "xxh3", "xxh64", "CRC-32",
        ] {
            let mut progress = Vec::new();
            let digest =
                ffx_ewf::verify_with_progress(image.to_str().unwrap(), algorithm, |done, total| {
                    progress.push((done, total));
                })
                .unwrap();
            assert_eq!(
                digest,
                compute_hash_str(&data, algorithm).unwrap(),
                "{algorithm} {compression:?}"
            );
            assert_eq!(progress.last(), Some(&(3, 3)));
            assert_eq!(
                progress
                    .iter()
                    .filter(|(done, total)| done == total)
                    .count(),
                1
            );
        }
    }
}
