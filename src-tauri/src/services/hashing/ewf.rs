// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use crate::ewf;

/// Choose the implementation before reading. Retrying a failed native read
/// could hide a damaged segment or a chunk checksum error.
pub(crate) fn verify_ewf_media(
    path: &str,
    algorithm: &str,
    progress_cb: &mut dyn FnMut(u64, u64),
) -> Result<String, String> {
    crate::services::acquisition::manifest::check_evidence(path)?;
    if !libewf_ffi::is_available() {
        if path.to_ascii_lowercase().ends_with(".e01") {
            return verify_rust_e01(path, algorithm, progress_cb);
        }
        return ewf::verify_with_progress(path, algorithm, progress_cb).map_err(|e| e.to_string());
    }
    let reader =
        libewf_ffi::EwfReader::open(path).map_err(|e| format!("libewf open failed: {e}"))?;
    if matches!(
        algorithm.to_ascii_lowercase().as_str(),
        "md5" | "sha1" | "sha-1" | "sha256" | "sha-256"
    ) {
        return reader
            .verify_media_hash(algorithm, progress_cb)
            .map_err(|e| format!("libewf verify failed: {e}"));
    }
    // The choice of display hash must not bypass the embedded integrity checks.
    let mut hasher = algorithm.parse::<crate::common::hash::StreamingHasher>()?;
    reader
        .verify_media_with(progress_cb, |bytes| hasher.update(bytes))
        .map_err(|e| format!("libewf verify failed: {e}"))?;
    Ok(hasher.finalize())
}

/// Builds without native libewf must also reject repaired tables and
/// inconsistent embedded digests before issuing a successful result.
fn verify_rust_e01(
    path: &str,
    algorithm: &str,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<String, String> {
    use crate::common::hash::StreamingHasher;
    let segments = ewf::get_segment_paths(path).map_err(|e| e.to_string())?;
    let info = ewf::info(path).map_err(|e| e.to_string())?;
    let reference = |algo: &str| {
        info.stored_hashes
            .iter()
            .find(|h| h.algorithm.replace('-', "").eq_ignore_ascii_case(algo))
            .map(|h| h.hash.to_ascii_lowercase())
    };
    let md5 = reference("MD5");
    let sha1 = reference("SHA1");
    libewf_ffi::check_ewf1_segments(&segments, md5.as_deref(), sha1.as_deref(), || Ok(()))
        .map_err(|e| e.to_string())?;
    let mut requested = algorithm.parse::<StreamingHasher>()?;
    let mut checks = Vec::new();
    for (name, expected) in [("MD5", md5), ("SHA1", sha1)] {
        if let Some(value) = expected {
            checks.push((name, value, name.parse::<StreamingHasher>()?));
        }
    }
    let mut reader = ewf::EwfHandle::open(path).map_err(|e| e.to_string())?;
    let total = info.total_size;
    let mut done = 0u64;
    for index in 0..reader.get_chunk_count() {
        let bytes = reader
            .read_chunk_no_cache(index)
            .map_err(|e| e.to_string())?;
        if bytes.is_empty() || bytes.len() as u64 > total - done {
            return Err("Invalid E01 chunk length".into());
        }
        requested.update(&bytes);
        for (_, _, hasher) in &mut checks {
            hasher.update(&bytes);
        }
        done += bytes.len() as u64;
        if done < total {
            progress(done, total);
        }
    }
    if done == 0 || done != total {
        return Err("Incomplete E01 media".into());
    }
    for (name, value, hasher) in checks {
        if !hasher.finalize().eq_ignore_ascii_case(&value) {
            return Err(format!("Embedded {name} mismatch"));
        }
    }
    progress(done, total);
    Ok(requested.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use libewf_ffi::{EwfFormat, EwfWriter, EwfWriterConfig};
    use sha2::Digest;

    #[test]
    fn both_readers_check_embedded_digests_for_other_algorithms() {
        if !libewf_ffi::is_available() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let data = vec![42u8; 32768 * 3];
        for valid in [true, false] {
            let base = tmp.path().join(if valid { "good" } else { "wrong" });
            let mut writer = EwfWriter::create(
                &base,
                EwfWriterConfig {
                    format: EwfFormat::Encase6,
                    media_size: Some(data.len() as u64),
                    ..Default::default()
                },
            )
            .unwrap();
            writer.write_all(&data).unwrap();
            let md5 = if valid {
                hex::encode(md5::Md5::digest(&data))
            } else {
                "f".repeat(32)
            };
            writer.set_md5_hash(&md5).unwrap();
            writer
                .set_sha1_hash(&hex::encode(sha1::Sha1::digest(&data)))
                .unwrap();
            writer.close().unwrap();
            let path = base.with_extension("E01");
            for verify in [verify_ewf_media, verify_rust_e01] {
                let mut complete = false;
                let result = verify(path.to_str().unwrap(), "sha512", &mut |n, t| {
                    complete |= n == t
                });
                if valid {
                    assert_eq!(
                        result.unwrap().to_lowercase(),
                        hex::encode(sha2::Sha512::digest(&data))
                    );
                } else {
                    assert!(result.unwrap_err().contains("MD5"));
                }
                assert_eq!(complete, valid);
            }
        }
    }
}
