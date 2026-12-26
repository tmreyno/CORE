//! Quick structural inspection of EWF1 and AD1 parts. The fingerprint tracks
//! inventory changes only. It cannot substitute for reading and hashing media.
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const MAX_PARTS: u32 = 10_000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentInventory {
    expected: Option<u32>,
    available: usize,
    issues: Vec<String>,
    parts: Vec<InventoryPart>,
    fingerprint: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InventoryPart {
    number: u32,
    path: String,
    size: Option<u64>,
    issue: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Ad1,
    E01,
}

impl Format {
    fn number(self, ext: &str) -> Option<u32> {
        let ext = ext.to_ascii_lowercase();
        let digits = match self {
            Self::Ad1 => ext.strip_prefix("ad").filter(|s| !s.starts_with('0'))?,
            Self::E01 => {
                let suffix = ext.strip_prefix('e').filter(|s| s.len() == 2)?;
                let [a, b] = *suffix.as_bytes().first_chunk::<2>()?;
                if a.is_ascii_lowercase() && b.is_ascii_lowercase() {
                    return Some(100 + u32::from(a - b'a') * 26 + u32::from(b - b'a'));
                }
                suffix
            }
        };
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok().filter(|n| *n != 0)
    }

    fn path(self, source: &Path, number: u32) -> PathBuf {
        if number == 1 {
            return source.into();
        }
        let ext = match self {
            Self::Ad1 => format!("ad{number}"),
            Self::E01 if number < 100 => format!("E{number:02}"),
            Self::E01 => {
                let n = number - 100;
                format!(
                    "E{}{}",
                    (b'A' + (n / 26) as u8) as char,
                    (b'A' + (n % 26) as u8) as char
                )
            }
        };
        source.with_extension(ext)
    }
}

// Normal discovery stops at a gap. Keep later parts visible and preserve
// the exact stem and on-disk suffix instead of guessing the case of a path.
fn siblings(source: &Path, format: Format) -> Result<BTreeMap<u32, PathBuf>, String> {
    let parent = source
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let entries = match fs::read_dir(parent) {
        Ok(dir) => dir,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(format!("Cannot list the evidence folder. {e}")),
    };
    let mut files = BTreeMap::new();
    for entry in entries {
        let path = entry
            .map_err(|e| format!("Cannot read the evidence folder. {e}"))?
            .path();
        if path.file_stem() != source.file_stem() {
            continue;
        }
        let Some(n) = path
            .extension()
            .and_then(|ext| ext.to_str())
            .and_then(|ext| format.number(ext))
        else {
            continue;
        };
        if n > MAX_PARTS {
            return Err(format!(
                "Segment number exceeds the inventory limit of {MAX_PARTS}."
            ));
        }
        if files.insert(n, path).is_some() {
            return Err(format!(
                "Multiple filenames identify segment {n}. Check the evidence folder."
            ));
        }
    }
    // A same-stem .eml or .exe is not an EWF segment in a small set.
    if format == Format::E01 && !files.contains_key(&99) && !files.contains_key(&100) {
        files.retain(|n, _| *n <= 99);
    }
    // On a case-sensitive volume, the selected name must be available to
    // readers even if a case variant of the primary was found in this folder.
    if files.get(&1).is_some_and(|p| p != source) && !source.try_exists().unwrap_or(false) {
        files.remove(&1);
    }
    Ok(files)
}

#[derive(Default)]
struct Layout {
    expected: Option<u32>,
    span: Option<u64>,
    footer: u64,
    next_required: u32,
}

impl Layout {
    fn ad1(&mut self, file: &mut File, n: u32, size: u64) -> Result<(), String> {
        let mut buf = [0; 44];
        file.read_exact(&mut buf)
            .map_err(|e| format!("Short AD1 header. {e}"))?;
        if &buf[..16] != b"ADSEGMENTEDFILE\0" {
            return Err("Invalid AD1 signature".into());
        }
        let field = |offset: usize| u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap());
        if field(0x18) != n {
            return Err(format!(
                "Header identifies part {} instead of {n}",
                field(0x18)
            ));
        }
        let count = field(0x1c);
        let span = u64::from(field(0x22)) * 65_536;
        if !(n..=MAX_PARTS).contains(&count) || field(0x28) != 512 || span == 0 {
            return Err("Invalid AD1 segment count or layout".into());
        }
        if self.expected.is_some_and(|known| known != count)
            || self.span.is_some_and(|known| known != span)
        {
            return Err("AD1 segment count or fragment size differs from the set".into());
        }
        self.expected = Some(count);
        self.span = Some(span);
        if size <= 512 || size > span || (n < count && size != span) {
            return Err(format!(
                "Unexpected AD1 length of {size} bytes for a {span}-byte segment"
            ));
        }
        if n == 1 {
            let mut logical = [0; 92];
            file.seek(SeekFrom::Start(512))
                .and_then(|_| file.read_exact(&mut logical))
                .map_err(|e| format!("Short AD1 logical header. {e}"))?;
            if &logical[..14] != b"ADLOGICALIMAGE" {
                return Err("Invalid AD1 logical header".into());
            }
            // FTK v4 records logical addresses, excluding physical headers.
            // These are lower bounds only. Some producers omit both footers.
            if logical[16..20] == 4u32.to_le_bytes() {
                self.footer = u64::from_le_bytes(logical[60..68].try_into().unwrap())
                    .max(u64::from_le_bytes(logical[76..84].try_into().unwrap()));
            }
        }
        if n == count && self.footer >= (span - 512) * u64::from(n - 1) + (size - 512) {
            return Err(
                "AD1 footer address exceeds the available data. Check the last part.".into(),
            );
        }
        Ok(())
    }

    fn ewf(&mut self, file: &mut File, n: u32, size: u64) -> Result<(), String> {
        let mut header = [0; 13];
        file.read_exact(&mut header)
            .map_err(|e| format!("Short E01 header. {e}"))?;
        if &header[..8] != b"EVF\x09\r\n\xff\0" {
            return Err("Invalid E01 signature".into());
        }
        let part = u32::from(u16::from_le_bytes([header[9], header[10]]));
        if part != n {
            return Err(format!("Header identifies part {part} instead of {n}"));
        }
        if size < 13 + 76 * 2 {
            return Err("Truncated E01 section headers".into());
        }
        let mut section = [0; 76];
        file.read_exact(&mut section)
            .map_err(|e| format!("Cannot read first E01 section. {e}"))?;
        if !valid_checksum(&section) {
            return Err("Invalid first E01 section checksum".into());
        }
        file.seek(SeekFrom::End(-76))
            .and_then(|_| file.read_exact(&mut section))
            .map_err(|e| format!("Cannot read E01 end record. {e}"))?;
        let kind = section[..16].split(|b| *b == 0).next().unwrap();
        let position = u64::from_le_bytes(section[16..24].try_into().unwrap());
        let length = u64::from_le_bytes(section[24..32].try_into().unwrap());
        if !valid_checksum(&section)
            || position != size - 76
            || !matches!(length, 0 | 76)
            || !matches!(kind, b"next" | b"done")
        {
            return Err("Invalid E01 end record. The part may be truncated.".into());
        }
        if self.expected.is_some() {
            return Err("Unexpected part after the final E01 record".into());
        }
        if kind == b"done" {
            self.expected = Some(n);
        } else {
            self.next_required = n + 1;
        }
        Ok(())
    }
}

// EWF1 section descriptors store Adler-32 over the first 72 bytes.
fn valid_checksum(header: &[u8; 76]) -> bool {
    let (mut a, mut b) = (1u32, 0u32);
    for &v in &header[..72] {
        a += u32::from(v);
        b += a;
    }
    ((b % 65521) << 16 | (a % 65521)).to_le_bytes() == header[72..]
}

fn inventory(source: &Path) -> Result<SegmentInventory, String> {
    let format = match source.extension().and_then(|s| s.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("ad1") => Format::Ad1,
        Some(ext) if ext.eq_ignore_ascii_case("e01") => Format::E01,
        _ => return Err("Select the first .ad1 or .E01 file.".into()),
    };
    let files = siblings(source, format)?;
    let mut parts = Vec::new();
    let mut layout = Layout::default();
    let mut last = files.keys().next_back().copied().unwrap_or(1);
    let mut number = 1;
    let mut stamp = blake3::Hasher::new();
    let mut issues = Vec::new();
    while number <= last {
        let path = files
            .get(&number)
            .cloned()
            .unwrap_or_else(|| format.path(source, number));
        let mut size = None;
        let result = (|| {
            let meta = fs::metadata(&path).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => "Missing segment".to_owned(),
                _ => format!("Cannot inspect segment. {e}"),
            })?;
            if !meta.is_file() {
                return Err("Expected a regular file".into());
            }
            size = Some(meta.len());
            let modified = meta
                .modified()
                .map_err(|e| format!("Cannot read modification time. {e}"))?;
            stamp.update(
                &modified
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or_else(
                        |e| -(e.duration().as_nanos() as i128),
                        |d| d.as_nanos() as i128,
                    )
                    .to_le_bytes(),
            );
            let mut file = File::open(&path).map_err(|e| format!("Cannot open segment. {e}"))?;
            match format {
                Format::Ad1 => layout.ad1(&mut file, number, meta.len()),
                Format::E01 => layout.ewf(&mut file, number, meta.len()),
            }
        })();
        parts.push(InventoryPart {
            number,
            path: path.to_string_lossy().into_owned(),
            size,
            issue: result.err(),
        });
        last = last
            .max(layout.expected.unwrap_or(0))
            .max(layout.next_required);
        number += 1;
    }
    let available = parts.iter().filter(|p| p.size.is_some()).count();
    let errors = parts.iter().filter(|p| p.issue.is_some()).count();
    if errors > 0 {
        issues.push(format!("Parts requiring attention — {errors}"));
    }
    if layout.expected.is_none() {
        issues.push("Cannot establish the final segment count.".into());
    }
    stamp.update(&serde_json::to_vec(&parts).map_err(|e| e.to_string())?);
    Ok(SegmentInventory {
        expected: layout.expected,
        available,
        issues,
        parts,
        fingerprint: stamp.finalize().to_hex().to_string(),
    })
}

#[tauri::command]
pub async fn evidence_segment_inventory(path: String) -> Result<SegmentInventory, String> {
    if path.trim().is_empty() || path.chars().count() > 4096 || path.contains('\0') {
        return Err("Invalid image path.".into());
    }
    tauri::async_runtime::spawn_blocking(move || inventory(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn ad1(n: u32, count: u32) -> Vec<u8> {
        let mut bytes = vec![0; 65_536];
        bytes[..15].copy_from_slice(b"ADSEGMENTEDFILE");
        bytes[24..28].copy_from_slice(&n.to_le_bytes());
        bytes[28..32].copy_from_slice(&count.to_le_bytes());
        bytes[34..38].copy_from_slice(&1u32.to_le_bytes());
        bytes[40..44].copy_from_slice(&512u32.to_le_bytes());
        if n == 1 {
            bytes[512..526].copy_from_slice(b"ADLOGICALIMAGE");
            bytes[528..532].copy_from_slice(&4u32.to_le_bytes());
        }
        bytes
    }

    fn ewf(n: u16, done: bool) -> Vec<u8> {
        let mut bytes = b"EVF\x09\r\n\xff\0\x01".to_vec();
        bytes.extend(n.to_le_bytes());
        bytes.extend([0; 2]);
        for kind in [b"data", if done { b"done" } else { b"next" }] {
            let mut section = [0u8; 76];
            section[..4].copy_from_slice(kind);
            section[16] = 89;
            section[24] = 76;
            let (mut a, mut b) = (1u32, 0u32);
            for &v in &section[..72] {
                a = (a + u32::from(v)) % 65521;
                b = (b + a) % 65521;
            }
            section[72..].copy_from_slice(&(b << 16 | a).to_le_bytes());
            bytes.extend(section);
        }
        bytes
    }

    #[test]
    fn ad1_detects_missing_primary_and_checks_declared_count_without_payload_reads() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("case.1.AD1");
        fs::write(p.with_extension("AD2"), ad1(2, 3)).unwrap();
        fs::write(p.with_extension("ad3"), ad1(3, 3)).unwrap();
        fs::write(p.with_extension("ad1.txt"), b"log").unwrap();
        fs::write(p.with_extension("ad004"), b"sidecar").unwrap();
        let before = inventory(&p).unwrap();
        assert_eq!(before.expected, Some(3));
        assert_eq!(before.available, 2);
        assert_eq!(before.parts[0].size, None);
        assert!(before.parts[1].path.ends_with("case.1.AD2"));
        assert_eq!(before.parts.len(), 3);
        fs::write(&p, ad1(1, 3)).unwrap();
        let after = inventory(&p).unwrap();
        assert_ne!(before.fingerprint, after.fingerprint);
        assert!(after.issues.is_empty());
        assert_eq!(after.fingerprint, inventory(&p).unwrap().fingerprint);
        fs::write(p.with_extension("ad3"), ad1(3, 4)).unwrap();
        assert!(inventory(&p).unwrap().parts[2].issue.is_some());
    }

    #[test]
    fn ad1_rejects_short_parts_footer_past_end_and_unbounded_counts() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("disk.ad1");
        let mut head = ad1(1, 3);
        head[588..596].copy_from_slice(&185_000u64.to_le_bytes());
        fs::write(&p, head).unwrap();
        fs::write(p.with_extension("ad2"), &ad1(2, 3)[..6000]).unwrap();
        fs::write(p.with_extension("ad3"), &ad1(3, 3)[..1000]).unwrap();
        let set = inventory(&p).unwrap();
        assert_eq!(set.available, 3);
        assert!(set.parts[0].issue.is_none());
        assert!(set.parts[1].issue.as_ref().unwrap().contains("length"));
        assert!(set.parts[2].issue.as_ref().unwrap().contains("footer"));
        fs::write(&p, ad1(1, u32::MAX)).unwrap();
        assert!(inventory(&p).unwrap().parts[0].issue.is_some());
    }

    #[test]
    fn ewf_reports_interior_gap_and_missing_tail_without_guessing_an_end() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("evidence.E01");
        fs::write(&p, ewf(1, false)).unwrap();
        fs::write(p.with_extension("EML"), b"other file").unwrap();
        fs::write(p.with_extension("E01.txt"), b"sidecar").unwrap();
        let head = inventory(&p).unwrap();
        assert_eq!(head.expected, None);
        assert_eq!(head.parts.len(), 2);
        assert!(head.parts[1].issue.is_some());
        fs::write(p.with_extension("e03"), ewf(3, true)).unwrap();
        let gap = inventory(&p).unwrap();
        assert_eq!(gap.expected, Some(3));
        assert_eq!(gap.available, 2);
        assert!(gap.parts[1].issue.is_some());
        assert!(gap.parts[2].issue.is_none());
        fs::write(p.with_extension("E02"), ewf(2, false)).unwrap();
        let complete = inventory(&p).unwrap();
        assert_eq!(complete.expected, Some(3));
        assert!(complete.issues.is_empty());
        fs::remove_file(&p).unwrap();
        assert_eq!(inventory(&p).unwrap().parts[0].size, None);
    }

    #[test]
    fn ewf_validates_number_signature_and_terminator() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("disk.E01");
        for i in [0, 9, 46, 164] {
            let mut bytes = ewf(1, true);
            bytes[i] ^= 1;
            fs::write(&p, bytes).unwrap();
            let result = inventory(&p).unwrap();
            assert!(result.parts[0].issue.is_some());
            assert!(result.expected.is_none());
        }
        fs::write(&p, ewf(1, true)).unwrap();
        fs::write(p.with_extension("E02"), ewf(2, true)).unwrap();
        let extra = inventory(&p).unwrap();
        assert_eq!(extra.expected, Some(1));
        assert!(extra.parts[1].issue.is_some());
        assert!(inventory(&p.with_extension("E02")).is_err());
        assert!(inventory(&p.with_extension("zip")).is_err());
    }
}
