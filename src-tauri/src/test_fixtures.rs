//! Per-test fixtures. Optional local seeds never enter the repository or CI.
use libewf_ffi::{EwfFormat, EwfWriter, EwfWriterConfig};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

pub fn project_paths(dir: &Path) -> Vec<PathBuf> {
    if let Some(paths) = std::env::var_os("CORE_FFX_SEED_CFFX_PATHS") {
        return std::env::split_paths(&paths).collect();
    }
    let path = dir.join("sample.cffx");
    let raw = dir.join("sample.raw");
    std::fs::write(&raw, b"abc").unwrap();
    let timestamp = "2026-01-01T00:00:00Z";
    let project = serde_json::json!({
        "version": 2, "name": "Synthetic project", "root_path": dir,
        "created_at": timestamp, "saved_at": timestamp,
        "hash_history": {"files": {(raw.to_str().unwrap()): [{
            "algorithm": "SHA-256", "computed_at": timestamp,
            "hash_value": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        }]}}
    });
    std::fs::write(&path, project.to_string()).unwrap();
    vec![path]
}

pub const SAMPLE: &[u8] = b"CORE filesystem fixture";

/// Build a mountable disk with a nonempty file, then encode the same bytes as E01.
pub fn image_pair(dir: &Path) -> [PathBuf; 2] {
    let mut disk = Cursor::new(vec![0u8; 8 * 1024 * 1024]);
    fatfs::format_volume(&mut disk, fatfs::FormatVolumeOptions::new()).unwrap();
    disk.set_position(0);
    {
        let fs = fatfs::FileSystem::new(&mut disk, fatfs::FsOptions::new()).unwrap();
        let mut file = fs.root_dir().create_file("sample.txt").unwrap();
        file.write_all(SAMPLE).unwrap();
    }
    // A single MBR partition lets both VFS implementations discover the FAT
    // file. A bare volume could silently fall back to listing the raw disk.
    let mut bytes = vec![0u8; 1024 * 1024];
    let first_sector = (bytes.len() / 512) as u32;
    let sectors = (disk.get_ref().len() / 512) as u32;
    let entry = &mut bytes[446..462];
    entry[4] = 0x06; // FAT16
    entry[8..12].copy_from_slice(&first_sector.to_le_bytes());
    entry[12..16].copy_from_slice(&sectors.to_le_bytes());
    bytes[510..512].copy_from_slice(&[0x55, 0xaa]);
    bytes.extend_from_slice(disk.get_ref());
    let raw = dir.join("disk.raw");
    std::fs::write(&raw, &bytes).unwrap();
    let mut writer = EwfWriter::create(
        dir.join("image"),
        EwfWriterConfig {
            format: EwfFormat::Encase6,
            media_size: Some(bytes.len() as u64),
            ..Default::default()
        },
    )
    .unwrap();
    writer.write_all(&bytes).unwrap();
    writer.close().unwrap();
    [raw, dir.join("image.E01")]
}

pub fn decoded_sample() -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let seed = std::env::var_os("CORE_AUDIT_E01");
    let generated = seed.is_none();
    let path = seed
        .map(PathBuf::from)
        .unwrap_or_else(|| image_pair(dir.path())[1].clone());
    let reader = libewf_ffi::EwfReader::open(path).unwrap();
    let mut data = vec![0; 4 * 1024 * 1024];
    assert_eq!(reader.read_at(0, &mut data).unwrap(), data.len());
    if generated {
        let raw = std::fs::read(dir.path().join("disk.raw")).unwrap();
        assert_eq!(data, raw[..data.len()]);
    }
    data
}
