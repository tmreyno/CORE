//! The digest of the manifest is kept separately in the project/session.
//! A colocated checksum detects accidental changes but is not authentication.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::SystemTime,
};

pub(crate) const SUFFIX: &str = ".core-manifest.json";
const PIN: &str = ".core-manifest.sha256";
const MAX_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Member {
    name: String,
    bytes: u64,
    sha256: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    schema: u32,
    acquisition_id: String,
    tool_version: String,
    started_utc: String,
    closed_utc: String,
    recorded_utc: String,
    format: String,
    settings: Value,
    media: Option<Value>,
    write_protection: String,
    stream_bytes: u64,
    acquisition_stream_sha256: String,
    reopened_media_sha256: Option<String>,
    readback: String,
    segments: Vec<Member>,
    sector_log: Option<Member>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub path: String,
    pub sha256: String,
    pub acquisition_id: String,
    pub segment_count: usize,
    pub readback: String,
}

pub(crate) fn reserve_check(base: &str) -> Result<(), String> {
    for suffix in [SUFFIX, PIN, ".core-sectors.jsonl"] {
        let path = format!("{base}{suffix}");
        if Path::new(&path).try_exists().map_err(|e| e.to_string())? {
            return Err(format!(
                "Existing acquisition record {path}. Preserve it and choose another output name."
            ));
        }
    }
    Ok(())
}

fn stamp(path: &Path) -> Result<(u64, SystemTime), String> {
    let m = path
        .symlink_metadata()
        .map_err(|e| format!("Cannot inspect {}: {e}", path.display()))?;
    if !m.is_file() {
        return Err(format!("Expected a regular file at {}", path.display()));
    }
    Ok((m.len(), m.modified().map_err(|e| e.to_string())?))
}

fn digest(path: &Path, cancel: &AtomicBool) -> Result<Member, String> {
    let before = stamp(path)?;
    let mut file = File::open(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let mut hash = Sha256::new();
    let mut bytes = 0u64;
    let mut buf = vec![0; 1024 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Acquisition cancelled during manifest hashing".into());
        }
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Cannot hash {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        bytes += n as u64;
        if bytes > before.0 {
            return Err(format!("File grew during hashing: {}", path.display()));
        }
    }
    if bytes != before.0 || stamp(path)? != before {
        return Err(format!("File changed during hashing: {}", path.display()));
    }
    Ok(Member {
        name: path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Invalid member name")?
            .to_owned(),
        bytes,
        sha256: hex::encode(hash.finalize()),
    })
}

// Derive all paths from the selected base, never from untrusted JSON.
fn inventory(base: &str, format: &str) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    let raw = format == "dd";
    let prefix = if format == "Ex01" { "ex" } else { "e" };
    let p = Path::new(base);
    let stem = p
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Missing acquisition name")?;
    let parent = p
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    for entry in fs::read_dir(parent).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let Some(ext) = path
            .file_name()
            .and_then(|f| f.to_str())
            .and_then(|n| n.strip_prefix(stem))
            .and_then(|n| n.strip_prefix('.'))
        else {
            continue;
        };
        let ext = ext.to_ascii_lowercase();
        if raw {
            if ext == "dd" || (ext.len() >= 3 && ext.bytes().all(|b| b.is_ascii_digit())) {
                paths.push(path)
            }
        } else if ext.strip_prefix(prefix).is_some_and(|s| {
            s.len() == 2
                && (s.bytes().all(|b| b.is_ascii_digit())
                    || s.bytes().all(|b| b.is_ascii_alphabetic()))
        }) {
            paths.push(path);
        }
    }
    if raw {
        paths.sort_by_key(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .and_then(|e| e.parse::<usize>().ok())
                .unwrap_or(0)
        });
        for (i, path) in paths.iter().enumerate() {
            let expected = if i == 0 {
                format!("{stem}.dd")
            } else {
                format!("{stem}.{:03}", i + 1)
            };
            if path.file_name() != Some(expected.as_ref()) {
                return Err(format!("Unexpected or missing raw segment {expected}"));
            }
        }
    } else {
        paths.sort_by_cached_key(|p| p.to_string_lossy().to_ascii_lowercase());
    }
    if paths.is_empty() || paths[0].file_name() != Some(format!("{stem}.{format}").as_ref()) {
        return Err(format!("Missing primary segment {stem}.{format}"));
    }
    Ok(paths)
}

fn atomic_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(bytes)
        .and_then(|_| file.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    file.persist_noclobber(path)
        .map_err(|e| format!("Cannot publish {}: {e}", path.display()))?;
    Ok(())
}

pub(crate) struct Capture {
    pub base: String,
    pub format: String,
    pub started: String,
    pub settings: Value,
    pub size: u64,
    pub stream: String,
    pub media: Option<Value>,
}

pub(crate) struct Prepared {
    manifest: Manifest,
    base: String,
    stamps: Vec<(PathBuf, (u64, SystemTime))>,
}

impl Capture {
    pub fn prepare(self, expected: &[PathBuf], cancel: &AtomicBool) -> Result<Prepared, String> {
        let closed = chrono::Utc::now().to_rfc3339();
        let paths = inventory(&self.base, &self.format)?;
        if !paths
            .iter()
            .map(|p| p.file_name())
            .eq(expected.iter().map(|p| p.file_name()))
        {
            return Err("Acquisition segment inventory differs from writer output".into());
        }
        let mut stamps = vec![];
        let mut add = |p: &Path| {
            stamps.push((p.to_owned(), stamp(p)?));
            digest(p, cancel)
        };
        let segments = paths
            .iter()
            .map(|p| add(p))
            .collect::<Result<Vec<_>, _>>()?;
        let log = PathBuf::from(format!("{}.core-sectors.jsonl", self.base));
        let logged = self
            .media
            .as_ref()
            .is_some_and(|v| v["hasSectorLog"] == true);
        if log.try_exists().map_err(|e| e.to_string())? != logged {
            return Err("Sector accounting log missing or unexpected".into());
        }
        let sector_log = if logged { Some(add(&log)?) } else { None };
        let manifest = Manifest {
            schema: 1,
            acquisition_id: uuid::Uuid::new_v4().to_string(),
            tool_version: env!("CARGO_PKG_VERSION").into(),
            started_utc: self.started,
            closed_utc: closed,
            recorded_utc: String::new(),
            format: self.format,
            settings: self.settings,
            media: self.media,
            write_protection: "unconfirmed".into(),
            stream_bytes: self.size,
            acquisition_stream_sha256: self.stream,
            reopened_media_sha256: None,
            readback: String::new(),
            segments,
            sector_log,
        };
        Ok(Prepared {
            manifest,
            base: self.base,
            stamps,
        })
    }
}
impl Prepared {
    pub fn publish(mut self, reopened: Option<&str>, compromised: bool) -> Result<Receipt, String> {
        let m = &mut self.manifest;
        if reopened.is_some_and(|h| h != m.acquisition_stream_sha256 || compromised) {
            return Err("Invalid readback result".into());
        }
        for (path, before) in self.stamps {
            if stamp(&path)? != before {
                return Err(format!("{} changed after capture", path.display()));
            }
        }
        if inventory(&self.base, &m.format)?
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy())
            .ne(m.segments.iter().map(|s| s.name.as_str()))
        {
            return Err("Segment inventory changed during readback".into());
        }
        m.recorded_utc = chrono::Utc::now().to_rfc3339();
        m.readback = if compromised {
            "compromised"
        } else if reopened.is_some() {
            "verified"
        } else {
            "skipped"
        }
        .into();
        m.reopened_media_sha256 = reopened.map(str::to_owned);
        let data = serde_json::to_vec_pretty(m).map_err(|e| e.to_string())?;
        if data.len() as u64 > MAX_BYTES {
            return Err("Acquisition manifest exceeds size limit".into());
        }
        let path = format!("{}{SUFFIX}", self.base);
        let sha256 = hex::encode(Sha256::digest(&data));
        atomic_new(Path::new(&path), &data)?;
        atomic_new(
            Path::new(&format!("{}{PIN}", self.base)),
            format!("{sha256}\n").as_bytes(),
        )?;
        Ok(Receipt {
            path,
            sha256,
            acquisition_id: m.acquisition_id.clone(),
            segment_count: m.segments.len(),
            readback: m.readback.clone(),
        })
    }
}

fn bounded(path: &str, limit: u64) -> Result<Vec<u8>, String> {
    let (size, _) = stamp(Path::new(path))?;
    if size > limit {
        return Err(format!("Oversized acquisition record {path}"));
    }
    let mut data = vec![];
    File::open(path)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() as u64 != size {
        return Err(format!("Changed acquisition record {path}"));
    }
    Ok(data)
}

pub(crate) fn check(base: &str, expected: Option<&str>) -> Result<Receipt, String> {
    check_member(base, expected, None, &AtomicBool::new(false))
}

fn check_member(
    base: &str,
    expected: Option<&str>,
    member: Option<&Path>,
    cancel: &AtomicBool,
) -> Result<Receipt, String> {
    let path = format!("{base}{SUFFIX}");
    let data = bounded(&path, MAX_BYTES)?;
    let sha256 = hex::encode(Sha256::digest(&data));
    let local = bounded(&format!("{base}{PIN}"), 128)?;
    if local != format!("{sha256}\n").as_bytes()
        || expected.is_some_and(|s| !s.eq_ignore_ascii_case(&sha256))
    {
        return Err("Manifest SHA-256 mismatch. Preserve the acquisition and investigate.".into());
    }
    let m: Manifest =
        serde_json::from_slice(&data).map_err(|e| format!("Invalid acquisition manifest: {e}"))?;
    if m.schema != 1 || !matches!(m.format.as_str(), "dd" | "E01" | "Ex01") {
        return Err("Unsupported acquisition manifest".into());
    }
    let paths = inventory(base, &m.format)?;
    if member.is_some_and(|file| !paths.iter().any(|p| p.file_name() == file.file_name())) {
        return Err("Selected file is not part of this acquisition".into());
    }
    if paths.len() != m.segments.len() {
        return Err("Segment count changed".into());
    }
    let mut stamps = Vec::new();
    for (p, s) in paths.iter().zip(&m.segments) {
        stamps.push(stamp(p)?);
        if digest(p, cancel)? != *s {
            return Err(format!(
                "Segment name, size or SHA-256 mismatch: {}",
                p.display()
            ));
        }
    }
    let log = PathBuf::from(format!("{base}.core-sectors.jsonl"));
    let actual = if log.try_exists().map_err(|e| e.to_string())? {
        Some(digest(&log, cancel)?)
    } else {
        None
    };
    if actual != m.sector_log {
        return Err("Sector accounting log changed".into());
    }
    for (p, before) in paths.iter().zip(stamps) {
        if stamp(p)? != before {
            return Err(format!(
                "Segment changed during manifest check: {}",
                p.display()
            ));
        }
    }
    if paths != inventory(base, &m.format)?
        || bounded(&path, MAX_BYTES)? != data
        || bounded(&format!("{base}{PIN}"), 128)? != local
    {
        return Err("Acquisition records changed during manifest check".into());
    }
    if m.readback != "verified"
        || m.reopened_media_sha256.as_ref() != Some(&m.acquisition_stream_sha256)
        || m.media
            .as_ref()
            .is_some_and(|v| v["unreadable"] != 0 || v["zeroFilled"] != 0)
        || Path::new(&format!("{base}.core-pending"))
            .try_exists()
            .map_err(|e| e.to_string())?
    {
        return Err(format!(
            "Source verification unavailable. Acquisition readback was {} or remains pending.",
            m.readback
        ));
    }
    Ok(Receipt {
        path,
        sha256,
        acquisition_id: m.acquisition_id,
        segment_count: paths.len(),
        readback: m.readback,
    })
}

fn base_for_image(path: &str) -> Option<String> {
    let p = Path::new(path);
    let ext = p.extension()?.to_str()?.to_ascii_lowercase();
    let ewf = ext
        .strip_prefix("ex")
        .or_else(|| ext.strip_prefix('e'))
        .is_some_and(|tail| tail.len() == 2 && tail.bytes().all(|b| b.is_ascii_alphanumeric()));
    if !(ext == "dd" || ewf || (ext.len() >= 3 && ext.bytes().all(|b| b.is_ascii_digit()))) {
        return None;
    }
    Some(p.with_extension("").to_str()?.to_owned())
}

/// Refuse verification if acquisition was interrupted or read errors remain.
pub(crate) fn check_evidence(path: &str) -> Result<(), String> {
    check_evidence_with_cancel(path, &AtomicBool::new(false))
}

pub(crate) fn check_evidence_with_cancel(path: &str, cancel: &AtomicBool) -> Result<(), String> {
    let p = Path::new(path);
    let base = p.with_extension("");
    for name in [p, base.as_path()] {
        let pending = format!("{}.core-pending", name.display());
        if Path::new(&pending)
            .try_exists()
            .map_err(|e| format!("Cannot inspect {pending}: {e}"))?
        {
            return Err(format!("Incomplete or compromised acquisition. Cannot verify {path}. Preserve {pending} and any sector log."));
        }
        let map = format!("{}.core-sectors.jsonl", name.display());
        if Path::new(&map)
            .try_exists()
            .map_err(|e| format!("Cannot inspect {map}: {e}"))?
        {
            // A missing terminal record is not a clean bill of health.
            let mut f = File::open(&map).map_err(|e| e.to_string())?;
            let len = f.metadata().map_err(|e| e.to_string())?.len();
            f.seek(SeekFrom::Start(len.saturating_sub(512)))
                .map_err(|e| e.to_string())?;
            let mut tail = Vec::new();
            f.take(512)
                .read_to_end(&mut tail)
                .map_err(|e| e.to_string())?;
            let clean = tail
                .strip_suffix(b"\n")
                .and_then(|t| t.rsplit(|b| *b == b'\n').next())
                .and_then(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
                .is_some_and(|v| {
                    v["event"] == "summary" && v["unreadable"] == 0 && v["zeroFilled"] == 0
                });
            if !clean {
                return Err(format!(
                    "Unresolved media read errors. Cannot verify {path}. See {map}"
                ));
            }
        }
    }
    check_attached(path, cancel)
}

fn check_attached(path: &str, cancel: &AtomicBool) -> Result<(), String> {
    let Some(base) = base_for_image(path) else {
        return Ok(());
    };
    for suffix in [SUFFIX, PIN] {
        if Path::new(&format!("{base}{suffix}"))
            .try_exists()
            .map_err(|e| e.to_string())?
        {
            check_member(&base, None, Some(Path::new(path)), cancel)?;
            break;
        }
    }
    Ok(())
}

pub(crate) type Pins = std::collections::HashMap<String, String>;

pub(crate) fn check_pin(path: &str, pins: &Pins) -> Result<(), String> {
    if let Some(base) = base_for_image(path) {
        let file = format!("{base}{SUFFIX}");
        if let Some(pin) = pins.get(&file) {
            if hex::encode(Sha256::digest(bounded(&file, MAX_BYTES)?)) != *pin {
                return Err(format!("Manifest differs from project history: {file}"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{ewf_export, raw_export};
    #[test]
    fn writer_manifest_roundtrip_and_tamper_matrix() {
        for kind in ["dd", "E01", "Ex01"] {
            let root = tempfile::tempdir().unwrap();
            let out = root.path().join("out");
            fs::create_dir(&out).unwrap();
            let src = root.path().join("source");
            let data: Vec<u8> = (0..3 * 1024 * 1024).map(|n| (n % 251) as u8).collect();
            fs::write(&src, &data).unwrap();
            let base = out.join("case.1").to_str().unwrap().to_string();
            let opts = serde_json::json!({"sourcePaths":[src],"outputPath":base,"format":kind,"compression":"none","segmentSize":2097152,
            "caseNumber":"CASE-1","examinerName":"Test examiner","evidenceNumber":"1","verifyAfterWrite":true});
            let receipt = if kind == "dd" {
                raw_export::create_image(serde_json::from_value(opts).unwrap(), |_| {})
                    .unwrap()
                    .manifest
            } else {
                ewf_export::create_image(serde_json::from_value(opts).unwrap(), |_| {})
                    .unwrap()
                    .manifest
            };
            let pin = Some(receipt.sha256.as_str());
            let original = fs::read(&receipt.path).unwrap();
            let m: Manifest = serde_json::from_slice(&original).unwrap();
            assert_eq!(
                m.acquisition_stream_sha256,
                hex::encode(Sha256::digest(&data))
            );
            assert_eq!(m.settings["caseNumber"], "CASE-1");
            assert_eq!(m.settings["examinerName"], "Test examiner");
            assert_eq!(m.write_protection, "unconfirmed");
            assert!(m.segments.len() > 1);
            check(&base, pin).unwrap();
            let other = if kind == "dd" { "E01" } else { "dd" };
            let cancel = AtomicBool::new(true);
            assert!(check_attached(&format!("{base}.{kind}"), &cancel)
                .unwrap_err()
                .contains("cancelled"));
            cancel.store(false, Ordering::Relaxed);
            assert!(check_attached(&format!("{base}.{other}"), &cancel).is_err());
            check_attached(&format!("{base}.{kind}"), &cancel).unwrap();
            let last = out.join(&m.segments.last().unwrap().name);
            let mut bytes = fs::read(&last).unwrap();
            bytes[0] ^= 1;
            fs::write(&last, &bytes).unwrap();
            assert!(check(&base, pin).is_err());
            assert!(
                check_attached(out.join(&m.segments[0].name).to_str().unwrap(), &cancel).is_err()
            );
            bytes[0] ^= 1;
            fs::write(&last, &bytes).unwrap();
            let moved = out.join("moved");
            fs::rename(&last, &moved).unwrap();
            assert!(check(&base, pin).is_err());
            fs::rename(&moved, &last).unwrap();
            let extra = format!(
                "{base}.{}",
                match kind {
                    "dd" => "003",
                    "E01" => "E03",
                    _ => "Ex03",
                }
            );
            fs::write(&extra, b"extra").unwrap();
            assert!(check(&base, pin).is_err());
            fs::remove_file(extra).unwrap();
            fs::remove_file(&receipt.path).unwrap();
            assert!(check(&base, pin).is_err());
            let edited = String::from_utf8(original.clone())
                .unwrap()
                .replace("CASE-1", "CASE-2");
            fs::write(&receipt.path, &edited).unwrap();
            assert!(check(&base, pin).is_err());
            fs::write(
                format!("{base}{PIN}"),
                format!("{}\n", hex::encode(Sha256::digest(edited.as_bytes()))),
            )
            .unwrap();
            assert!(check(&base, pin).is_err());
            fs::write(&receipt.path, &original).unwrap();
            fs::write(format!("{base}{PIN}"), format!("{}\n", receipt.sha256)).unwrap();
            check(&base, pin).unwrap();
            if let Some(folder) = std::env::var_os("CORE_TEST_MANIFEST_SAMPLES") {
                let target = Path::new(&folder).join(kind);
                fs::create_dir(&target).unwrap();
                for entry in fs::read_dir(&out).unwrap() {
                    let file = entry.unwrap();
                    fs::copy(file.path(), target.join(file.file_name())).unwrap();
                }
            }
            eprintln!("{kind}: {} segments, intact + byte flip, rename, extra segment, missing/edited manifest, rewritten adjacent checksum, restoration passed",m.segments.len());
        }
    }

    #[test]
    fn log_binding_and_unverified_outcomes() {
        for state in ["verified", "skipped", "compromised"] {
            let dir = tempfile::tempdir().unwrap();
            let base = dir.path().join("case").to_str().unwrap().to_string();
            let path = PathBuf::from(format!("{base}.dd"));
            let log = format!("{base}.core-sectors.jsonl");
            fs::write(&path, b"data").unwrap();
            fs::write(&log, b"event\n").unwrap();
            let hash = hex::encode(Sha256::digest(b"data"));
            let capture = Capture {
                base: base.clone(),
                format: "dd".into(),
                started: chrono::Utc::now().to_rfc3339(),
                size: 4,
                stream: hash.clone(),
                settings: Value::Null,
                media: Some(serde_json::json!({"hasSectorLog":true,"unreadable":0,"zeroFilled":0})),
            };
            let receipt = capture
                .prepare(&[path], &AtomicBool::new(false))
                .unwrap()
                .publish(
                    (state == "verified").then_some(hash.as_str()),
                    state == "compromised",
                )
                .unwrap();
            assert_eq!(receipt.readback, state);
            assert_eq!(
                check(&base, Some(&receipt.sha256)).is_ok(),
                state == "verified"
            );
            fs::write(&log, b"edit!\n").unwrap();
            assert!(check(&base, Some(&receipt.sha256)).is_err());
            fs::remove_file(log).unwrap();
            assert!(check(&base, Some(&receipt.sha256)).is_err());
        }
    }
}

#[cfg(test)]
#[test]
fn independent_project_record_survives_reopen_and_history_deletion() {
    use crate::project_db::{DbExportRecord, ProjectDatabase};
    let root = tempfile::tempdir().unwrap();
    let db_path = root.path().join("test.ffxdb");
    let db = ProjectDatabase::open(&db_path).unwrap();
    let base = root.path().join("case");
    let manifest = base.with_extension("core-manifest.json");
    let bytes = b"original";
    fs::write(&manifest, bytes).unwrap();
    let hash = hex::encode(Sha256::digest(bytes));
    let mut record:DbExportRecord=serde_json::from_value(serde_json::json!({
        "id":"test","exportType":"raw","destination":base,"sourcePathsJson":"[]","startedAt":"2026-12-25","initiatedBy":"test",
        "status":"in_progress","totalFiles":1,"totalBytes":512,"encrypted":false
    })).unwrap();
    db.insert_export(&record).unwrap();
    record.status = "completed".into();
    record.options_json =
        Some(serde_json::json!({"manifest":{"path":manifest,"sha256":hash}}).to_string());
    record.manifest_hash = Some("0".repeat(64));
    assert!(db.update_export(&record).is_err());
    assert_eq!(db.get_exports(None).unwrap()[0].status, "in_progress");
    record.manifest_hash = Some(hash);
    db.update_export(&record).unwrap();
    db.delete_export("test").unwrap();
    drop(db);
    let pins = ProjectDatabase::open(&db_path)
        .unwrap()
        .manifest_pins()
        .unwrap();
    assert_eq!(pins.len(), 1);
    let image = base.with_extension("dd");
    let path = image.to_str().unwrap();
    check_pin(path, &pins).unwrap();
    fs::write(&manifest, b"modified").unwrap();
    assert!(check_pin(path, &pins).is_err());
    fs::remove_file(&manifest).unwrap();
    assert!(check_pin(path, &pins).is_err());
}
