//! Validate recorded facts before rendering. The optional report package binds
//! rendered files to independently pinned acquisition manifests and segments.
//! This is not a signature, or a second logical read of an EWF image.
use super::{types::*, OutputFormat, ReportError, ReportGenerator, ReportResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

fn invalid(reason: &str) -> ReportError {
    ReportError::Validation(reason.into())
}
fn check(ok: bool, reason: &str) -> ReportResult<()> {
    if ok {
        Ok(())
    } else {
        Err(invalid(reason))
    }
}

pub(super) fn algorithm(name: &str) -> Result<HashAlgorithm, String> {
    match name.trim().to_ascii_uppercase().as_str() {
        "SHA-256" | "SHA256" => Ok(HashAlgorithm::SHA256),
        "SHA-1" | "SHA1" => Ok(HashAlgorithm::SHA1),
        "SHA-512" | "SHA512" => Ok(HashAlgorithm::SHA512),
        "MD5" => Ok(HashAlgorithm::MD5),
        "BLAKE2B" | "BLAKE2" => Ok(HashAlgorithm::Blake2b),
        "BLAKE3" => Ok(HashAlgorithm::Blake3),
        "XXH3" | "XXHASH3" => Ok(HashAlgorithm::XXH3),
        "XXH64" | "XXHASH64" => Ok(HashAlgorithm::XXH64),
        _ => Err(format!("Unsupported report hash algorithm {name}")),
    }
}

fn digest_ok(kind: HashAlgorithm, value: &str) -> bool {
    let n = match kind {
        HashAlgorithm::SHA1 => 40,
        HashAlgorithm::SHA256 | HashAlgorithm::Blake3 => 64,
        HashAlgorithm::SHA512 | HashAlgorithm::Blake2b => 128,
        HashAlgorithm::MD5 | HashAlgorithm::XXH3 => 32,
        HashAlgorithm::XXH64 => 16,
    };
    value.len() == n && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn check_id<'a>(set: &mut HashSet<&'a str>, id: &'a str) -> ReportResult<()> {
    check(
        !id.is_empty() && id == id.trim() && !id.chars().any(char::is_control) && set.insert(id),
        "Empty, invalid or repeated identifier",
    )
}

pub(super) fn validate(r: &ForensicReport) -> ReportResult<()> {
    let mut evidence = HashSet::new();
    for e in &r.evidence_items {
        check_id(&mut evidence, &e.evidence_id)?;
    }
    let mut findings = HashSet::new();
    for f in &r.findings {
        check_id(&mut findings, &f.finding_id)?;
    }
    for e in &r.timeline {
        if let Some(id) = &e.evidence_id {
            check(
                evidence.contains(id.as_str()),
                "Unknown timeline evidence ID",
            )?;
        }
    }
    for c in &r.chain_of_custody {
        let parties = (
            !c.released_by.trim().is_empty(),
            !c.received_by.trim().is_empty(),
        );
        check(
            parties == (true, true)
                || (parties == (false, false)
                    && c.purpose
                        .as_deref()
                        .is_some_and(|s| s.starts_with("Activity only"))),
            "A transfer requires both parties",
        )?;
        check(
            !c.evidence_id.trim().is_empty()
                && (evidence.is_empty() || evidence.contains(c.evidence_id.as_str())),
            "Unknown custody evidence ID",
        )?;
    }
    let mut items = HashSet::new();
    let mut numbers = HashSet::new();
    let mut transfers = HashSet::new();
    for c in r.coc_items.iter().flatten() {
        check_id(&mut items, &c.id)?;
        check_id(&mut numbers, &c.coc_number)?;
        let linked_id = c.extra.get("source_evidence_id").filter(|v| !v.is_null());
        check(
            !c.evidence_id.trim().is_empty()
                && match linked_id {
                    Some(link) => link.as_str().is_some_and(|id| evidence.contains(id)),
                    None => {
                        r.report_type.as_deref() == Some("chain_of_custody")
                            || evidence.is_empty()
                            || evidence.contains(c.evidence_id.as_str())
                    }
                },
            "Unknown custody item evidence ID",
        )?;
        check(
            !c.case_number.trim().is_empty() && c.case_number == r.case_info.case_number,
            "Custody item belongs to another case",
        )?;
        if c.extra.get("status").and_then(|v| v.as_str()) == Some("locked") {
            check(
                c.extra
                    .get("locked_by")
                    .and_then(|v| v.as_str())
                    .is_some_and(|v| !v.trim().is_empty())
                    && c.extra
                        .get("locked_at")
                        .and_then(|v| v.as_str())
                        .is_some_and(|v| chrono::DateTime::parse_from_rfc3339(v).is_ok()),
                "Locked custody item lacks lock details",
            )?;
        }
        for t in &c.transfers {
            check_id(&mut transfers, &t.id)?;
            check(
                chrono::DateTime::parse_from_rfc3339(&t.timestamp).is_ok()
                    && !t.released_by.trim().is_empty()
                    && !t.received_by.trim().is_empty(),
                "Incomplete handoff",
            )?;
        }
        for h in &c.intake_hashes {
            check(
                digest_ok(
                    algorithm(&h.algorithm).map_err(ReportError::Validation)?,
                    &h.value,
                ),
                "Invalid intake hash",
            )?;
        }
    }
    for (parent, h) in
        r.hash_records
            .iter()
            .map(|h| (None, h))
            .chain(r.evidence_items.iter().flat_map(|e| {
                e.acquisition_hashes
                    .iter()
                    .chain(&e.verification_hashes)
                    .map(move |h| (Some(e.evidence_id.as_str()), h))
            }))
    {
        check(
            !h.item.trim().is_empty() && digest_ok(h.algorithm, &h.value),
            "Missing item or malformed digest",
        )?;
        if let Some(reference) = &h.source_ref {
            check(
                reference.is_object() && reference.get("invalidSourceRef").is_none(),
                "Invalid hash source reference",
            )?;
            if let Some(id) = reference.get("evidence_id") {
                let id = id.as_str().ok_or_else(|| invalid("Invalid evidence ID"))?;
                check(
                    evidence.contains(id) && parent.is_none_or(|p| p == id),
                    "Hash attributed to another item",
                )?;
            }
            if reference.get("comparison_source").and_then(|v| v.as_str()) == Some("history") {
                check(
                    h.verified != Some(true),
                    "History alone cannot establish verification",
                )?;
            }
            if let Some(expected) = reference.get("expected_hash") {
                let expected = expected
                    .as_str()
                    .ok_or_else(|| invalid("Invalid comparison hash"))?;
                check(
                    digest_ok(h.algorithm, expected)
                        && h.verified
                            .is_none_or(|v| v == expected.eq_ignore_ascii_case(&h.value)),
                    "Contradictory hash status",
                )?;
            }
        }
        if h.verified.is_some() {
            check(
                h.source_id.as_ref().is_some_and(|v| !v.trim().is_empty()) || parent.is_some(),
                "Comparison has no source",
            )?;
        }
    }
    Ok(())
}

fn file_sha(path: &Path) -> ReportResult<(u64, String)> {
    check(
        fs::symlink_metadata(path)?.is_file(),
        "Expected regular file, no links",
    )?;
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    let mut len = 0;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        len += n as u64;
        hasher.update(&buf[..n]);
    }
    check(
        len > 0 && len == file.metadata()?.len(),
        "Empty or incomplete read",
    )?;
    Ok((len, format!("{:x}", hasher.finalize())))
}

/// Stage beside the destination, so the exclusive publication is on one filesystem.
pub(super) fn publish(
    path: &Path,
    render: impl FnOnce(&Path) -> ReportResult<()>,
) -> ReportResult<()> {
    stage(path, render)?.commit(path)
}

pub(super) struct StagedReport {
    file: tempfile::NamedTempFile,
    expected: (u64, String),
}

impl StagedReport {
    pub(super) fn description(&self) -> String {
        let name = self
            .file
            .path()
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let (bytes, hash) = &self.expected;
        format!("{bytes} bytes, SHA-256 {hash}. Temporary filename {name}")
    }

    pub(super) fn commit(self, path: &Path) -> ReportResult<()> {
        self.file.persist_noclobber(path).map_err(|e| e.error)?;
        check(
            file_sha(path)? == self.expected,
            "Published report failed readback",
        )
    }
}

pub(super) fn stage(
    path: &Path,
    render: impl FnOnce(&Path) -> ReportResult<()>,
) -> ReportResult<StagedReport> {
    check(!path.try_exists()?, "Report destination already exists")?;
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Missing report destination"))?;
    let stage = tempfile::Builder::new()
        .prefix(".core-report-")
        .tempfile_in(parent)?;
    render(stage.path())?;
    stage.as_file().sync_all()?;
    let expected = file_sha(stage.path())?;
    Ok(StagedReport {
        file: stage,
        expected,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    evidence_id: String,
    manifest: PathBuf,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Acquisition {
    schema: u32,
    started_utc: chrono::DateTime<chrono::Utc>,
    acquisition_id: String,
    settings: Settings,
    stream_bytes: u64,
    acquisition_stream_sha256: String,
    reopened_media_sha256: String,
    readback: String,
    format: String,
    segments: Vec<Segment>,
    write_protection: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    case_number: String,
}
#[derive(Deserialize)]
struct Segment {
    name: String,
    bytes: u64,
    sha256: String,
}
#[derive(Serialize, Deserialize, PartialEq)]
struct Binding {
    evidence_id: String,
    acquisition_id: String,
    manifest_sha256: String,
    write_protection: String,
    logical_bytes: u64,
    logical_sha256: String,
    segment_count: usize,
}

fn bind(r: &ForensicReport, sources: &[Source]) -> ReportResult<Vec<Binding>> {
    check(
        !sources.is_empty() && sources.len() == r.evidence_items.len(),
        "Source list does not cover evidence",
    )?;
    let mut bound = Vec::new();
    let mut seen = HashSet::new();
    for e in &r.evidence_items {
        let source = sources
            .iter()
            .find(|s| s.evidence_id == e.evidence_id)
            .ok_or_else(|| invalid("Missing source"))?;
        let path = &source.manifest;
        check(
            fs::symlink_metadata(path)?.is_file(),
            "Expected an acquisition manifest file",
        )?;
        let base = path
            .to_str()
            .and_then(|v| v.strip_suffix(".core-manifest.json"))
            .ok_or_else(|| invalid("Expected a CORE acquisition manifest"))?;
        crate::services::acquisition::manifest::check(base, Some(&source.sha256))
            .map_err(ReportError::Validation)?;
        let bytes = fs::read(path)?;
        check(
            format!("{:x}", Sha256::digest(&bytes)) == source.sha256,
            "Acquisition manifest changed",
        )?;
        let m: Acquisition = serde_json::from_slice(&bytes)?;
        check(
            m.schema == 1
                && !m.acquisition_id.trim().is_empty()
                && seen.insert(m.acquisition_id.clone())
                && !m.segments.is_empty()
                && m.stream_bytes > 0
                && m.readback == "verified"
                && digest_ok(HashAlgorithm::SHA256, &m.acquisition_stream_sha256)
                && m.acquisition_stream_sha256 == m.reopened_media_sha256,
            "Missing, compromised or unverified acquisition",
        )?;
        let info = e
            .image_info
            .as_ref()
            .ok_or_else(|| invalid("Missing image details"))?;
        check(
            r.case_info.case_number == m.settings.case_number
                && info.total_size == m.stream_bytes
                && info
                    .acquisition_date
                    .is_none_or(|time| time == m.started_utc)
                && info.format == m.format
                && info.segments.map(|n| n as usize) == Some(m.segments.len())
                && info
                    .file_names
                    .iter()
                    .eq(m.segments.iter().map(|s| &s.name)),
            "Case, size, format or segment list disagrees with acquisition",
        )?;
        for hashes in [&e.acquisition_hashes, &e.verification_hashes] {
            check(
                hashes.len() == 1
                    && hashes[0].source_id.as_ref() == Some(&m.acquisition_id)
                    && hashes[0].algorithm == HashAlgorithm::SHA256
                    && hashes[0].value == m.acquisition_stream_sha256
                    && hashes[0].verified != Some(false),
                "Logical SHA-256 or acquisition ID disagrees with manifest",
            )?;
        }
        let mut names = HashSet::new();
        for segment in &m.segments {
            let name = &segment.name;
            check(
                Path::new(name).file_name().and_then(|s| s.to_str()) == Some(name)
                    && !name.contains(['/', '\\'])
                    && names.insert(name),
                "Invalid or duplicate segment name",
            )?;
            let h = r
                .hash_records
                .iter()
                .filter(|h| h.source_id.as_ref() == Some(&m.acquisition_id) && &h.item == name)
                .collect::<Vec<_>>();
            check(
                h.len() == 1
                    && h[0].algorithm == HashAlgorithm::SHA256
                    && h[0].value == segment.sha256
                    && h[0].verified != Some(false)
                    && h[0]
                        .source_ref
                        .as_ref()
                        .and_then(|reference| reference.get("bytes"))
                        .is_none_or(|v| v.as_u64() == Some(segment.bytes))
                    && h[0]
                        .source_ref
                        .as_ref()
                        .and_then(|v| v["evidence_id"].as_str())
                        == Some(e.evidence_id.as_str()),
                "Segment report record is missing, duplicated or incorrect",
            )?;
            check(segment.bytes > 0, "Empty acquisition segment")?;
        }
        bound.push(Binding {
            evidence_id: e.evidence_id.clone(),
            acquisition_id: m.acquisition_id,
            manifest_sha256: source.sha256.clone(),
            write_protection: m.write_protection,
            logical_bytes: m.stream_bytes,
            logical_sha256: m.acquisition_stream_sha256,
            segment_count: m.segments.len(),
        });
    }
    check(
        r.hash_records.len() == bound.iter().map(|b| b.segment_count).sum::<usize>(),
        "Unexpected segment digest",
    )?;
    Ok(bound)
}

const FILES: [&str; 5] = [
    "report.json",
    "report.csv",
    "report.html",
    "report.docx",
    "report.pdf",
];
#[derive(Serialize, Deserialize, PartialEq)]
struct Entry {
    name: String,
    bytes: u64,
    sha256: String,
}
#[derive(Serialize, Deserialize)]
struct Manifest {
    schema: String,
    bindings: Vec<Binding>,
    files: Vec<Entry>,
}

fn inventory(dir: &Path) -> ReportResult<Vec<Entry>> {
    FILES
        .iter()
        .map(|name| {
            let (bytes, sha256) = file_sha(&dir.join(name))?;
            Ok(Entry {
                name: name.to_string(),
                bytes,
                sha256,
            })
        })
        .collect()
}

// Each field is a fixed key, an integer or a JSON value. The latter includes
// its JSON delimiters, so values such as "=1+1" are not spreadsheet formulas.
// Index -1 denotes a scalar, -2 denotes an empty list.
fn csv(r: &ForensicReport) -> ReportResult<Vec<u8>> {
    let value = serde_json::to_value(r)?;
    let mut out = Vec::from(&b"section,index,record_json\r\n"[..]);
    for (name, section) in value
        .as_object()
        .ok_or_else(|| invalid("Expected report object"))?
    {
        let mut row = |index: i64, record: &serde_json::Value| -> ReportResult<()> {
            write!(
                out,
                "{name},{index},\"{}\"\r\n",
                record.to_string().replace('"', "\"\"")
            )?;
            Ok(())
        };
        match section.as_array() {
            Some(items) if items.is_empty() => row(-2, section)?,
            Some(items) => {
                for (index, item) in items.iter().enumerate() {
                    row(index as i64, item)?;
                }
            }
            None => row(-1, section)?,
        }
    }
    Ok(out)
}

fn check_package_report(r: &ForensicReport) -> ReportResult<()> {
    validate(r)?;
    r.validate()
        .map_err(|v| ReportError::Validation(v.join(", ")))?;
    check(
        matches!(
            r.report_type.as_deref(),
            None | Some("examination" | "forensic_examination")
        ),
        "Use an examination report for complete packages",
    )?;
    let ids: HashSet<_> = r.evidence_items.iter().map(|e| &e.evidence_id).collect();
    check(
        r.findings.iter().all(|f| {
            !f.supporting_evidence.is_empty()
                && f.supporting_evidence.iter().all(|id| ids.contains(id))
        }) && r
            .timeline
            .iter()
            .all(|e| e.evidence_id.is_some() && !e.source.trim().is_empty()),
        "Unattributed finding or event",
    )
}

fn create(input: &Path, sources: &[Source], dir: &Path) -> ReportResult<String> {
    let r: ForensicReport = serde_json::from_slice(&fs::read(input)?)?;
    check_package_report(&r)?;
    check(!dir.try_exists()?, "Package destination already exists")?;
    let bindings = bind(&r, sources)?;
    let generator = ReportGenerator::new()?;
    // Exclusive creation reserves the destination. A cancelled run cannot
    // be accepted without a final manifest and an externally held digest.
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(dir)?;
    }
    #[cfg(not(unix))]
    fs::create_dir(dir)?;
    publish(&dir.join(FILES[0]), |p| {
        Ok(fs::write(p, serde_json::to_vec_pretty(&r)?)?)
    })?;
    publish(&dir.join(FILES[1]), |p| Ok(fs::write(p, csv(&r)?)?))?;
    for format in [OutputFormat::Html, OutputFormat::Docx, OutputFormat::Pdf] {
        let target = dir.join(format!("report.{}", format.extension()));
        generator.generate(&r, format, target)?;
    }
    let files = inventory(dir)?;
    check(
        bind(&r, sources)? == bindings,
        "Acquisition changed during export",
    )?;
    check(
        fs::read_dir(dir)?.count() == FILES.len(),
        "Unexpected package file",
    )?;
    check(
        files == inventory(dir)?,
        "Report changed before publication",
    )?;
    let manifest = Manifest {
        schema: "core-report-1".into(),
        bindings,
        files,
    };
    let data = serde_json::to_vec_pretty(&manifest)?;
    let pin = format!("{:x}", Sha256::digest(&data));
    publish(&dir.join("manifest.json"), |path| {
        Ok(fs::write(path, &data)?)
    })?;
    Ok(pin)
}

fn verify(dir: &Path, pin: &str, sources: &[Source]) -> ReportResult<()> {
    let path = dir.join("manifest.json");
    check(
        fs::symlink_metadata(dir)?.is_dir()
            && fs::symlink_metadata(&path)?.is_file()
            && fs::read_dir(dir)?.count() == FILES.len() + 1,
        "Invalid or incomplete report package",
    )?;
    let data = fs::read(&path)?;
    check(
        format!("{:x}", Sha256::digest(&data)) == pin,
        "Untrusted report manifest",
    )?;
    let m: Manifest = serde_json::from_slice(&data)?;
    check(
        m.schema == "core-report-1" && m.files == inventory(dir)?,
        "Report file set or digest changed",
    )?;
    let r: ForensicReport = serde_json::from_slice(&fs::read(dir.join(FILES[0]))?)?;
    check_package_report(&r)?;
    check(bind(&r, sources)? == m.bindings, "Source binding changed")?;
    check(
        fs::read_dir(dir)?.count() == FILES.len() + 1
            && fs::symlink_metadata(&path)?.is_file()
            && fs::read(&path)? == data
            && inventory(dir)? == m.files,
        "Report changed during verification",
    )?;
    check(
        fs::read(dir.join(FILES[1]))? == csv(&r)?,
        "CSV disagrees with JSON",
    )
}

/// CLI for reproducible reporting and externally anchored rechecks.
pub fn command(args: &[String]) -> ReportResult<()> {
    match args {
        [action,input,sources,out] if action=="create"=>{
            let sources:Vec<Source>=serde_json::from_slice(&fs::read(sources)?)?;
            let pin=create(Path::new(input),&sources,Path::new(out))?;
            println!("{}",serde_json::json!({"manifest_sha256":pin,"status":"created"}));
        }
        [action,dir,pin,sources] if action=="verify"=>{
            let sources:Vec<Source>=serde_json::from_slice(&fs::read(sources)?)?;
            verify(Path::new(dir),pin,&sources)?;
            println!("{}",serde_json::json!({"manifest_sha256":pin,"status":"report bytes and referenced acquisition segments match"}));
        }
        [action,input,output] if action=="form7"=>{
            let mut report:ForensicReport=serde_json::from_slice(&fs::read(input)?)?;
            report.report_type=Some("chain_of_custody".into());
            ReportGenerator::new()?.generate(&report,OutputFormat::Pdf,Path::new(output))?;
        }
        _=>return Err(invalid("Use create REPORT.json SOURCES.json NEW_DIR | verify DIR MANIFEST_SHA256 SOURCES.json | form7 REPORT.json NEW.pdf"))
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn required_facts_have_no_clock_or_algorithm_fallback() {
        for value in [
            json!({"description":"d"}),
            json!({"description":"d","timestamp":"2025-02-03T12:12:12"}),
        ] {
            assert!(serde_json::from_value::<TimelineEvent>(value).is_err());
        }
        assert!(serde_json::from_value::<CustodyRecord>(
            json!({"evidence_id":"A","released_by":"B","received_by":"C"})
        )
        .is_err());
        assert!(
            serde_json::from_value::<HashRecord>(json!({"item":"A","value":"a".repeat(64)}))
                .is_err()
        );
        assert!(serde_json::from_value::<HashRecord>(
            json!({"item":"A","value":"a".repeat(64),"algorithm":"unknown"})
        )
        .is_err());
        let event: TimelineEvent = serde_json::from_value(
            json!({"timestamp":"2025-02-03T12:12:12.3456789-09:00","description":"d"}),
        )
        .unwrap();
        assert_eq!(
            super::super::details::utc(&event.timestamp),
            "2025-02-03T21:12:12.345678900Z"
        );
    }

    #[test]
    fn attribution_and_comparison_preflight() {
        let r: ForensicReport = serde_json::from_value(json!({
            "evidence_items":[{"evidence_id":"A","verification_hashes":[{
                "item":"disk.E01","value":"a".repeat(64),"algorithm":"sha-256","verified":true,
                "source_ref":{"evidence_id":"A","expected_hash":"A".repeat(64)}
            }]}]
        }))
        .unwrap();
        validate(&r).unwrap();
        let mut changed = r.clone();
        changed.evidence_items.push(r.evidence_items[0].clone());
        assert!(validate(&changed).is_err());
        let mut changed = r.clone();
        changed.evidence_items[0].verification_hashes[0].value = "b".repeat(64);
        assert!(validate(&changed).is_err());
        changed.evidence_items[0].verification_hashes[0].verified = Some(false);
        validate(&changed).unwrap();
        changed.evidence_items[0].evidence_id = "other".into();
        assert!(validate(&changed).is_err());
    }

    #[test]
    fn exclusive_publish_does_not_expose_partial_data() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("report.json");
        assert!(publish(&p, |stage| {
            fs::write(stage, b"partial")?;
            Err(invalid("interrupted"))
        })
        .is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        assert!(publish(&p, |_| Ok(())).is_err());
        assert!(publish(&p, |stage| {
            fs::write(stage, b"new")?;
            fs::write(&p, b"racing writer")?;
            Ok(())
        })
        .is_err());
        assert_eq!(fs::read(&p).unwrap(), b"racing writer");
    }

    #[test]
    fn concurrent_report_writers_publish_one_intact_file_without_clobbering() {
        use std::{sync::mpsc, thread, time::Duration};

        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("report.json");
        let payloads = ["case-A", "case-B-with-a-longer-identifier"].map(|case| {
            let mut report = ForensicReport::default();
            report.case_info.case_number = case.into();
            serde_json::to_vec_pretty(&report).unwrap()
        });
        let results = thread::scope(|scope| {
            let (ready, staged) = mpsc::channel();
            let workers = payloads.each_ref().map(|bytes| {
                let (release, wait) = mpsc::channel();
                let ready = ready.clone();
                let dest = &dest;
                let handle = scope.spawn(move || {
                    publish(dest, |stage| {
                        fs::write(stage, bytes)?;
                        ready.send(stage.to_owned()).unwrap();
                        wait.recv_timeout(Duration::from_secs(10)).unwrap();
                        Ok(())
                    })
                });
                (release, handle)
            });
            // Both writers passed the initial existence check and rendered
            // separate files. Neither may publish until both are ready.
            let first = staged.recv_timeout(Duration::from_secs(10)).unwrap();
            let second = staged.recv_timeout(Duration::from_secs(10)).unwrap();
            assert_ne!(first, second);
            assert!(!dest.try_exists().unwrap());
            for (release, _) in &workers {
                release.send(()).unwrap();
            }
            workers.map(|(_, handle)| handle.join().unwrap())
        });
        let (winner, loser) = match &results {
            [Ok(()), Err(ReportError::Io(err))] => (0, err),
            [Err(ReportError::Io(err)), Ok(())] => (1, err),
            other => panic!("Expected one exclusive publication, got {other:?}"),
        };
        assert_eq!(loser.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&dest).unwrap(), payloads[winner]);
        assert!(publish(&dest, |_| panic!("existing output must be rejected")).is_err());
        assert_eq!(fs::read(&dest).unwrap(), payloads[winner]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn package_csv_round_trips_formula_like_and_multiline_text() {
        let r = ForensicReport {
            notes: Some(" =2+2,\r\n\"two\"".into()),
            ..Default::default()
        };
        let bytes = csv(&r).unwrap();
        let mut reader = csv::Reader::from_reader(bytes.as_slice());
        let rows = reader.records().collect::<Result<Vec<_>, _>>().unwrap();
        let record = &rows.iter().find(|row| &row[0] == "notes").unwrap()[2];
        assert!(record.starts_with('"'));
        assert_eq!(
            serde_json::from_str::<String>(record).unwrap(),
            r.notes.unwrap()
        );
    }
}
