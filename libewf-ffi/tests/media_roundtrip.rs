use libewf_ffi::*;
#[test]
fn reject_sector_tail_before_creating_output() {
    let tmp = tempfile::tempdir().unwrap();
    for format in [
        EwfFormat::Encase5,
        EwfFormat::Encase6,
        EwfFormat::Encase7,
        EwfFormat::V2Encase7,
        EwfFormat::FtkImager,
    ] {
        let config = EwfWriterConfig {
            format,
            media_size: Some(33279),
            ..Default::default()
        };
        assert!(
            matches!(EwfWriter::create(tmp.path().join("test"),config), Err(Error::InvalidParam(message)) if message.contains("whole number"))
        );
    }
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
}

#[test]
fn ex01_preserves_zero_and_repeated_pattern_chunks() {
    let mut data = vec![0; 32768 * 4];
    data[0] = 1;
    data[65536..98304].copy_from_slice(&[1u8, 2, 3, 4, 5, 6, 7, 8].repeat(4096));
    for method in [EwfCompressionMethod::Deflate, EwfCompressionMethod::Bzip2] {
        for compression in [
            EwfCompression::None,
            EwfCompression::Fast,
            EwfCompression::Best,
        ] {
            let dir = tempfile::tempdir().unwrap();
            let mut writer = EwfWriter::create(
                dir.path().join("case"),
                EwfWriterConfig {
                    format: EwfFormat::V2Encase7,
                    compression_method: method,
                    compression,
                    media_size: Some(data.len() as u64),
                    ..Default::default()
                },
            )
            .unwrap();
            writer.write_all(&data).unwrap();
            writer.close().unwrap();
            let reader = EwfReader::open(dir.path().join("case.Ex01")).unwrap();
            let mut decoded = vec![0xff; data.len()];
            assert_eq!(reader.read_at(0, &mut decoded).unwrap(), data.len());
            assert!(
                decoded == data,
                "reopened media differs with {method:?} {compression:?}"
            );
        }
    }
}
