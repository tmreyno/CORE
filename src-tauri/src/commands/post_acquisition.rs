//! Verify the bytes actually persisted, bypassing the interactive hash cache.
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

fn compare(expected: &str, actual: String) -> Result<(), String> {
    if actual != expected {
        return Err(format!(
            "SHA-256 mismatch: source {expected}, reopened image {actual}"
        ));
    }
    Ok(())
}

fn report(done: u64, size: u64, emit: &mut impl FnMut(f64)) {
    // Reserve 100% for a successful comparison.
    emit(50.0 + 49.0 * done as f64 / size.max(1) as f64);
}

pub(super) fn verify_ewf(
    path: &Path,
    size: u64,
    expected: &str,
    cancel: &AtomicBool,
    mut emit: impl FnMut(f64),
) -> Result<(), String> {
    let reader = libewf_ffi::EwfReader::open(path)
        .map_err(|e| format!("Cannot reopen {}: {e}", path.display()))?;
    if reader.media_size() != size {
        return Err(format!(
            "Expected {size} media bytes, reopened {}",
            reader.media_size()
        ));
    }
    let actual = reader
        .try_verify_media_hash("sha256", |done, total| {
            report(done, total, &mut emit);
            if cancel.load(Ordering::Relaxed) {
                return Err(libewf_ffi::Error::Io(std::io::Error::new(
                    std::io::ErrorKind::Interrupted,
                    "Verification cancelled",
                )));
            }
            Ok(())
        })
        .map_err(|e| e.to_string())?;
    compare(expected, actual)
}

pub(super) fn verify_raw(
    paths: &[PathBuf],
    size: u64,
    expected: &str,
    cancel: &AtomicBool,
    mut emit: impl FnMut(f64),
) -> Result<(), String> {
    // Use exactly the ordered set created by this acquisition (.dd, .002, ...).
    let mut hash = Sha256::new();
    let mut done = 0u64;
    let mut buf = vec![0; 4 * 1024 * 1024];
    report(0, size, &mut emit);
    for path in paths {
        let mut file = std::fs::File::open(path)
            .map_err(|e| format!("Cannot reopen {}: {e}", path.display()))?;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Verification cancelled".into());
            }
            let n = file
                .read(&mut buf)
                .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
            if n == 0 {
                break;
            }
            if n as u64 > size - done {
                return Err(format!("Reopened image exceeds {size} bytes"));
            }
            hash.update(&buf[..n]);
            done += n as u64;
            report(done, size, &mut emit);
        }
    }
    if done != size {
        return Err(format!("Expected {size} media bytes, reopened {done}"));
    }
    compare(expected, hex::encode(hash.finalize()))
}

/// Survives process death. Presence always means incomplete or unverified.
/// Never infer verification from absence (verification can be disabled).
pub(super) struct PendingImage {
    path: PathBuf,
    primary: PathBuf,
    armed: bool,
}
impl PendingImage {
    pub(super) fn begin(base: &str, primary: PathBuf, size: u64) -> Result<Self, String> {
        use std::io::Write;
        super::acquisition_manifest::reserve_check(base)?;
        if primary.try_exists().map_err(|e| e.to_string())? {
            return Err(format!(
                "Output already exists and will not be overwritten: {}",
                primary.display()
            ));
        }
        let path = PathBuf::from(format!("{base}.core-pending"));
        let mut file = std::fs::File::create_new(&path)
            .map_err(|e| format!("Cannot reserve {}: {e}. Preserve any interrupted output and choose a fresh image name.",path.display()))?;
        let pending = Self {
            path,
            primary,
            armed: true,
        };
        writeln!(file,"INCOMPLETE OR UNVERIFIED\nExpected source bytes: {size}\nPreserve this output. Reacquire to a new name or independently verify against the original source.")
            .and_then(|_|file.sync_all()).map_err(|e|format!("Cannot persist pending acquisition: {e}"))?;
        Ok(pending)
    }

    pub(super) fn finish(mut self) -> Result<(), String> {
        std::fs::remove_file(&self.path)
            .map_err(|e| format!("Cannot clear {}: {e}", self.path.display()))?;
        self.armed = false;
        Ok(())
    }
}
impl Drop for PendingImage {
    fn drop(&mut self) {
        // The writer's cleanup guard runs first. Retained images keep the warning.
        if self.armed && !std::thread::panicking() && matches!(self.primary.try_exists(), Ok(false))
        {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
