//! Verified stream export. The destination is explicitly chosen by the caller,
//! never formed by appending an untrusted evidence path.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::Path,
};

mod tree;
pub use tree::{export_ntfs_selection, export_ntfs_tree, ExportStatus};

const CHUNK: usize = 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct ExportReceipt {
    pub size: u64,
    pub sha256: String,
}

/// Publish only after a complete read-back. An interrupted process can leave
/// a private staging file, but cannot expose a partial file at the final name.
pub fn export_verified(
    destination: &Path,
    size: u64,
    read: impl FnMut(u64, usize) -> Result<Vec<u8>, String>,
    cancelled: impl Fn() -> bool,
) -> Result<ExportReceipt, String> {
    export_with_times(destination, size, None, read, cancelled)
}

fn export_with_times(
    destination: &Path,
    size: u64,
    times: Option<std::fs::FileTimes>,
    mut read: impl FnMut(u64, usize) -> Result<Vec<u8>, String>,
    cancelled: impl Fn() -> bool,
) -> Result<ExportReceipt, String> {
    let check = || {
        if cancelled() {
            Err("Export cancelled".to_string())
        } else {
            Ok(())
        }
    };
    check()?;
    let dir = destination
        .parent()
        .filter(|_| destination.file_name().is_some())
        .ok_or("Invalid export destination")?;
    let io = |err: std::io::Error| format!("Export I/O error: {err}");
    let mut stage = tempfile::Builder::new()
        .prefix(".core-export-")
        .suffix(".partial")
        .tempfile_in(dir)
        .map_err(io)?;
    let mut hash = Sha256::new();
    let mut offset = 0;
    while offset < size {
        check()?;
        let requested = (size - offset).min(CHUNK as u64) as usize;
        let bytes = read(offset, requested)?;
        if bytes.len() != requested {
            return Err(format!(
                "Export read at {offset}: expected {requested}, got {}",
                bytes.len()
            ));
        }
        stage.write_all(&bytes).map_err(io)?;
        hash.update(&bytes);
        offset += requested as u64;
    }
    check()?;
    stage.flush().map_err(io)?;
    if size != 0 {
        stage.as_file().sync_data().map_err(io)?;
    }
    let digest = hash.finalize();
    {
        let mut saved = stage.reopen().map_err(io)?;
        let mut actual = Sha256::new();
        let mut buffer = [0u8; 65536];
        let mut total = 0u64;
        loop {
            check()?;
            let n = saved.read(&mut buffer).map_err(io)?;
            if n == 0 {
                break;
            }
            actual.update(&buffer[..n]);
            total += n as u64;
        }
        if total != size || actual.finalize() != digest {
            return Err("Export read-back failed size or SHA-256 verification".into());
        }
    }
    if let Some(times) = times {
        stage.as_file().set_times(times).map_err(io)?;
    }
    check()?;
    stage
        .persist_noclobber(destination)
        .map_err(|e| io(e.error))?;
    Ok(ExportReceipt {
        size,
        sha256: hex::encode(digest),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, fs};

    #[test]
    fn failed_reads_do_not_publish_or_leave_staging_files() {
        let dir = tempfile::tempdir().unwrap();
        for fault in [Ok(vec![]), Ok(vec![1, 2]), Err("read error".to_string())] {
            let dest = dir.path().join("output");
            let result = export_verified(
                &dest,
                CHUNK as u64 + 1,
                |o, len| {
                    if o == 0 {
                        Ok(vec![1; len])
                    } else {
                        fault.clone()
                    }
                },
                || false,
            );
            assert!(result.is_err());
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn cancellation_before_publication_does_not_replace_data() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("existing");
        fs::write(&dest, b"original").unwrap();
        let cancel = Cell::new(false);
        let err = export_verified(
            &dest,
            1,
            |_, _| {
                cancel.set(true);
                Ok(vec![2])
            },
            || cancel.get(),
        )
        .unwrap_err();
        assert!(err.contains("cancelled"));
        assert_eq!(fs::read(dest).unwrap(), b"original");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn empty_and_unicode_destinations_are_exclusive() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("Δ test");
        let receipt = export_verified(&dest, 0, |_, _| panic!(), || false).unwrap();
        assert_eq!(
            receipt.sha256,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert!(export_verified(&dest, 1, |_, _| Ok(vec![1]), || false).is_err());
        assert_eq!(fs::metadata(dest).unwrap().len(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn destination_symlink_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("original");
        let dest = dir.path().join("alias");
        fs::write(&target, b"original").unwrap();
        std::os::unix::fs::symlink(&target, &dest).unwrap();
        assert!(export_verified(&dest, 1, |_, _| Ok(vec![1]), || false).is_err());
        assert_eq!(fs::read(target).unwrap(), b"original");
    }
}
