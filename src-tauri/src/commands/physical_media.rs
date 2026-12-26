//! Device reads have stricter semantics than ordinary files. Never infer a bad
//! sector from EOF, a failed seek, or a generic access or disconnect error.
use serde_json::json;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

const SECTOR_ATTEMPTS: u32 = 3;
const MAX_CONSECUTIVE_LOSS: u64 = 128;

trait Source: Read + Seek {}
impl<T: Read + Seek> Source for T {}

pub(super) struct Media {
    file: Box<dyn Source>,
    cursor: u64,
    source: String,
    pub size: u64,
    pub sector: u32,
    allow_fill: bool,
    map: String,
    log: Option<File>,
    unreadable: u64,
    filled: u64,
    consecutive: u64,
}

fn is_device(path: &str) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        std::fs::metadata(path)
            .is_ok_and(|m| m.file_type().is_block_device() || m.file_type().is_char_device())
    }
    #[cfg(not(unix))]
    {
        path.to_ascii_lowercase().starts_with(r"\\.\physicaldrive")
    }
}

#[cfg(windows)]
mod windows;

#[cfg(windows)]
use windows::check_destination;

// A device node and its mounted filesystems have unrelated path prefixes.
#[cfg(unix)]
fn check_destination(path: &str, output: &str) -> Result<(), String> {
    let source = std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
    let disks = super::device::get_physical_disks_cached()?;
    let source_name = source.to_string_lossy().replace("/dev/rdisk", "/dev/disk");
    let disk = disks.iter().find(|d| {
        d.whole_disk_path.eq_ignore_ascii_case(&source_name)
            || d.device_path.eq_ignore_ascii_case(path)
            || d.partitions.iter().any(|p| p == &source_name)
    });
    if disk.is_some_and(|d| d.is_boot_disk) {
        return Err("Refusing to acquire the running system's boot disk".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let parent = Path::new(output)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let destination = parent
            .metadata()
            .map_err(|e| format!("Cannot inspect destination: {e}"))?
            .dev();
        let root = Path::new("/").metadata().map_err(|e| e.to_string())?.dev();
        let mut nodes = vec![source_name.as_str()];
        if let Some(d) = disk {
            nodes.push(&d.whole_disk_path);
            nodes.extend(d.partitions.iter().map(String::as_str));
        }
        for node in nodes {
            if let Ok(m) = std::fs::metadata(node) {
                if m.rdev() == destination || m.rdev() == root {
                    return Err("Source device contains the destination or the running system. Select a separate disk.".into());
                }
            }
        }
    }
    Ok(())
}

fn media_error(e: &io::Error) -> bool {
    #[cfg(unix)]
    {
        e.raw_os_error() == Some(libc::EIO)
    }
    #[cfg(not(unix))]
    {
        matches!(e.raw_os_error(), Some(23 | 27 | 1117))
    }
}

pub(super) fn check_evidence(path: &str) -> Result<(), String> {
    check_evidence_with_cancel(path, &AtomicBool::new(false))
}

pub(super) fn check_evidence_with_cancel(path: &str, cancel: &AtomicBool) -> Result<(), String> {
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
    super::acquisition_manifest::check_attached(path, cancel)
}

impl Media {
    pub(super) fn provenance(&self) -> serde_json::Value {
        let identity = if is_device(&self.source) {
            super::device::get_physical_disks_cached()
                .ok()
                .and_then(|ds| {
                    ds.into_iter().find(|d| {
                        d.device_path == self.source
                            || d.whole_disk_path == self.source
                            || d.partitions.contains(&self.source)
                    })
                })
        } else {
            None
        };
        json!({"device":self.source,"reportedDisk":identity,"capacity":self.size,"logicalSectorBytes":self.sector,
            "sectorAttempts":SECTOR_ATTEMPTS,"consecutiveLossLimit":MAX_CONSECUTIVE_LOSS,
            "allowZeroFill":self.allow_fill,"hasSectorLog":self.log.is_some(),"unreadable":self.unreadable,
            "zeroFilled":self.filled,"zeroFilledBytes":self.filled*self.sector as u64})
    }

    pub fn probe(paths: &[String], output: &str, allow_fill: bool) -> Result<Option<Self>, String> {
        #[cfg(test)]
        if let Some(mut m) = TEST_MEDIA.with(|m| m.borrow_mut().take()) {
            m.allow_fill = allow_fill;
            return Ok(Some(m));
        }
        let Some(path) = paths.iter().find(|p| is_device(p)) else {
            return Ok(None);
        };
        if paths.len() != 1 {
            return Err("Acquire one physical device at a time to preserve sector offsets.".into());
        }
        check_destination(path, output)?;
        let file = File::open(path).map_err(|e| format!("Cannot open {path}: {e}"))?;
        let (size, sector) = super::device::device_geometry(&file, path)?;
        Self::new(Box::new(file), path, output, size, sector, allow_fill).map(Some)
    }

    fn new(
        file: Box<dyn Source>,
        source: &str,
        output: &str,
        size: u64,
        sector: u32,
        allow_fill: bool,
    ) -> Result<Self, String> {
        if !(512..=65536).contains(&sector)
            || !sector.is_power_of_two()
            || size == 0
            || !size.is_multiple_of(sector as u64)
        {
            return Err(format!(
                "Invalid device geometry: {size} bytes, {sector} bytes per sector"
            ));
        }
        let map = format!("{output}.core-sectors.jsonl");
        if Path::new(&map).try_exists().map_err(|e| e.to_string())? {
            return Err(format!(
                "Preserve the existing sector log {map}. Choose a new output name."
            ));
        }
        Ok(Self {
            file,
            cursor: 0,
            source: source.into(),
            size,
            sector,
            allow_fill,
            map,
            log: None,
            unreadable: 0,
            filled: 0,
            consecutive: 0,
        })
    }

    fn record(&mut self, value: serde_json::Value) -> Result<(), String> {
        let mut write = || -> io::Result<()> {
            if self.log.is_none() {
                let mut f = File::create_new(&self.map)?;
                writeln!(
                    f,
                    "{}",
                    json!({"event":"geometry","source":self.source,"bytes":self.size,"sectorBytes":self.sector,
                    "maxSectorAttempts":SECTOR_ATTEMPTS,"allowZeroFill":self.allow_fill})
                )?;
                self.log = Some(f);
            }
            let f = self.log.as_mut().unwrap();
            writeln!(f, "{value}")?;
            f.sync_all()
        };
        write().map_err(|e| {
            format!(
                "Cannot persist sector accounting {}: {e}. Acquisition aborted.",
                self.map
            )
        })
    }

    // Reposition on EVERY attempt. A failed read can advance the device cursor
    // and leave a partially modified destination buffer.
    fn attempt(
        &mut self,
        offset: u64,
        buf: &mut [u8],
        cancel: &AtomicBool,
    ) -> Result<Option<io::Error>, String> {
        if cancel.load(Ordering::Relaxed) {
            return Err("Acquisition cancelled".into());
        }
        if self
            .file
            .seek(SeekFrom::Start(offset))
            .map_err(|e| format!("Cannot seek {} to byte {offset}: {e}", self.source))?
            != offset
        {
            return Err(format!(
                "Device seek returned wrong offset at byte {offset}"
            ));
        }
        match self.file.read(buf) {
            Ok(n) if n == buf.len() => Ok(None),
            Ok(n) => Err(format!(
                "Incomplete device read at byte {offset}: expected {}, got {n}. No substitution allowed.",
                buf.len()
            )),
            Err(e) if media_error(&e) || e.kind() == io::ErrorKind::Interrupted => Ok(Some(e)),
            Err(e) => Err(format!("Cannot read {} at byte {offset}: {e}",self.source)),
        }
    }

    pub fn read(
        &mut self,
        offset: u64,
        buf: &mut [u8],
        cancel: &AtomicBool,
        mut mark: impl FnMut(u64) -> Result<(), String>,
    ) -> Result<usize, String> {
        let width = self.sector as usize;
        if buf.is_empty()
            || !buf.len().is_multiple_of(width)
            || !offset.is_multiple_of(width as u64)
            || buf.len() as u64 > self.size.saturating_sub(offset)
        {
            return Err("Invalid physical read range".into());
        }
        let Some(error) = self.attempt(offset, buf, cancel)? else {
            self.consecutive = 0;
            return Ok(buf.len());
        };
        // One bulk probe, then individually retry each logical sector at its
        // original offset. Never charge every sector in a failed block as bad.
        self.record(json!({"event":"blockError","offset":offset,"length":buf.len(),"error":error.to_string()}))?;
        for (i, block) in buf.chunks_exact_mut(width).enumerate() {
            let pos = offset + (i * width) as u64;
            let lba = pos / width as u64;
            let mut failures = Vec::new();
            let mut media_failures = 0;
            for attempt in 1..=SECTOR_ATTEMPTS {
                match self.attempt(pos, block, cancel)? {
                    None => {
                        self.consecutive = 0;
                        if attempt > 1 {
                            self.record(json!({"event":"recovered","lba":lba,"offset":pos,"attempts":attempt,"errors":failures}))?
                        }
                        break;
                    }
                    Some(e) => {
                        media_failures += u32::from(media_error(&e));
                        failures.push(e.to_string());
                        if attempt < SECTOR_ATTEMPTS {
                            continue;
                        }
                        if media_failures != SECTOR_ATTEMPTS {
                            return Err(format!("Read interrupted at LBA {lba}, retries exhausted. No substitution."));
                        }
                        self.unreadable += 1;
                        self.consecutive += 1;
                        let fill = self.allow_fill && self.consecutive <= MAX_CONSECUTIVE_LOSS;
                        if fill {
                            block.fill(0);
                            self.filled += 1
                        }
                        self.record(json!({"event":"unreadable","lba":lba,"offset":pos,"length":width,"attempts":attempt,"errors":failures,"zeroFilled":fill}))?;
                        if !fill {
                            self.summary()?;
                            return Err(format!("Unreadable sector at LBA {lba} after {attempt} attempts. Acquisition stopped and unverified. See {}",self.map));
                        }
                        mark(lba)?;
                    }
                }
            }
        }
        Ok(buf.len())
    }

    fn summary(&mut self) -> Result<(), String> {
        if self.log.is_some() {
            self.record(json!({"event":"summary","unreadable":self.unreadable,"zeroFilled":self.filled,"zeroFilledBytes":self.filled*self.sector as u64}))?;
        }
        Ok(())
    }

    pub fn finish(&mut self) -> Result<(), String> {
        self.summary()?;
        if self.unreadable > 0 {
            return Err(format!("Compromised acquisition retained, unverified: {} unreadable sector(s), {} zero-filled ({} bytes). See {}",self.unreadable,self.filled,self.filled*self.sector as u64,self.map));
        }
        Ok(())
    }
}

#[cfg(test)]
thread_local! {static TEST_MEDIA:std::cell::RefCell<Option<Media>>=const {std::cell::RefCell::new(None)};}

// The standalone device copy command uses strict mode only.
impl Read for Media {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = Media::read(self, self.cursor, buf, &AtomicBool::new(false), |_| Ok(()))
            .map_err(io::Error::other)?;
        self.cursor += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{ewf_export, raw_export};
    use sha2::{Digest, Sha256};
    use std::{collections::BTreeMap, io::Cursor};

    // Simulate a device that may advance the cursor and dirty the destination
    // before returning EIO. Test only, injected below the actual writer.
    struct Disk {
        data: Cursor<Vec<u8>>,
        width: usize,
        faults: BTreeMap<u64, usize>,
        errno: i32,
    }
    #[cfg(unix)]
    const IO_ERROR: i32 = libc::EIO;
    #[cfg(not(unix))]
    const IO_ERROR: i32 = 1117;

    impl Seek for Disk {
        fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
            self.data.seek(p)
        }
    }
    impl Read for Disk {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            let pos = self.data.position();
            let lba = pos / self.width as u64;
            let end = lba + (b.len() / self.width) as u64;
            if let Some((_, n)) = self.faults.range_mut(lba..end).find(|(_, n)| **n > 0) {
                *n -= 1;
                b.fill(0xee);
                self.data.set_position(pos + 7);
                return Err(io::Error::from_raw_os_error(self.errno));
            }
            self.data.read(b)
        }
    }
    fn device(
        base: &str,
        width: usize,
        bytes: &[u8],
        faults: &[(u64, usize)],
        fill: bool,
    ) -> Media {
        let disk = Disk {
            data: Cursor::new(bytes.to_owned()),
            width,
            faults: faults.iter().copied().collect(),
            errno: IO_ERROR,
        };
        Media::new(
            Box::new(disk),
            "test-device",
            base,
            bytes.len() as u64,
            width as u32,
            fill,
        )
        .unwrap()
    }
    fn events(base: &str) -> Vec<serde_json::Value> {
        std::fs::read_to_string(format!("{base}.core-sectors.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[test]
    fn physical_writer_matrix() {
        for width in [512, 4096] {
            for kind in ["raw", "e01", "encase6", "encase7", "ex01", "ftk"] {
                for mode in ["clean", "retry", "stop", "fill", "skip-fill"] {
                    let dir = tempfile::tempdir().unwrap();
                    let base = dir.path().join("image").to_str().unwrap().to_owned();
                    let src: Vec<u8> = (0..128).flat_map(|i| vec![i + 1; width]).collect();
                    let fill = mode.ends_with("fill");
                    let faults = match mode {
                        "clean" => vec![],
                        "retry" => vec![(7, 3)],
                        _ => vec![(0, 99), (1, 99), (35, 99), (127, 99)],
                    };
                    let m = device(&base, width, &src, &faults, fill);
                    TEST_MEDIA.with(|cell| *cell.borrow_mut() = Some(m));
                    let opts = json!({"outputPath":base,"sourcePaths":["test-device"],"zeroFillUnreadable":fill,
                        "verifyAfterWrite":mode!="skip-fill","format":kind,"compression":"none"});
                    let mut complete = false;
                    let result = if kind != "raw" {
                        ewf_export::create_image(serde_json::from_value(opts).unwrap(), |p| {
                            complete |= p.phase == "Complete"
                        })
                        .map(|r| r.verified_sha256)
                    } else {
                        raw_export::create_image(serde_json::from_value(opts).unwrap(), |p| {
                            complete |= p.phase == "Complete"
                        })
                        .map(|r| r.verified_sha256)
                    };
                    eprintln!("{kind} {width} {mode} Complete={complete} result={result:?}");
                    let path = format!(
                        "{base}.{}",
                        match kind {
                            "raw" => "dd",
                            "ex01" => "Ex01",
                            _ => "E01",
                        }
                    );
                    if kind == "ftk" && fill {
                        TEST_MEDIA.with(|cell| cell.borrow_mut().take());
                        assert!(!complete && result.unwrap_err().contains("FTK E01"));
                        assert!(!Path::new(&path).exists());
                        continue;
                    }
                    if mode == "clean" || mode == "retry" {
                        assert!(complete, "{result:?}");
                        assert_eq!(result.unwrap(), Some(hex::encode(Sha256::digest(&src))));
                        check_evidence(&path).unwrap();
                        if mode == "retry" {
                            let log = events(&base);
                            assert_eq!(log[2]["event"], "recovered");
                            assert_eq!(log[2]["attempts"], 3);
                            assert_eq!(log.last().unwrap()["unreadable"], 0);
                        }
                        continue;
                    }
                    assert!(!complete);
                    let err = result.unwrap_err();
                    let log = events(&base);
                    let bad: Vec<_> = log.iter().filter(|e| e["event"] == "unreadable").collect();
                    assert!(bad
                        .iter()
                        .all(|e| e["attempts"] == 3 && e["zeroFilled"] == fill));
                    if mode == "stop" {
                        assert!(err.contains("Unreadable sector"), "{err}");
                        assert_eq!(bad.len(), 1);
                        assert_eq!(log.last().unwrap()["zeroFilled"], 0);
                        assert!(!Path::new(&path).exists());
                        continue;
                    }
                    assert!(err.contains("Compromised"), "{err}");
                    let manifest: serde_json::Value = serde_json::from_slice(
                        &std::fs::read(format!("{base}.core-manifest.json")).unwrap(),
                    )
                    .unwrap();
                    assert_eq!(manifest["readback"], "compromised");
                    assert!(manifest["reopenedMediaSha256"].is_null());
                    assert_eq!(manifest["media"]["zeroFilled"], 4);
                    assert_eq!(manifest["media"]["unreadable"], 4);
                    assert!(manifest["sectorLog"]["sha256"].is_string());
                    assert_eq!(bad.len(), 4);
                    assert_eq!(log.last().unwrap()["zeroFilledBytes"], 4 * width);
                    let mut expected = src;
                    for (entry, lba) in bad.iter().zip([0, 1, 35, 127]) {
                        assert_eq!(entry["lba"], lba);
                        assert_eq!(entry["offset"], lba * width);
                        expected[lba * width..(lba + 1) * width].fill(0);
                    }
                    if mode == "fill" {
                        eprintln!(
                            "Sector accounting: {}",
                            serde_json::Value::Array(log.clone())
                        );
                        if let Some(folder) = std::env::var_os("CORE_TEST_SECTOR_SAMPLES") {
                            let target = Path::new(&folder).join(format!("{kind}-{width}"));
                            std::fs::create_dir(&target).unwrap();
                            for file in std::fs::read_dir(dir.path()).unwrap() {
                                let file = file.unwrap();
                                std::fs::copy(file.path(), target.join(file.file_name())).unwrap();
                            }
                        }
                    }
                    assert!(Path::new(&format!("{base}.core-pending")).exists());
                    assert!(check_evidence(&path).is_err());
                    std::fs::remove_file(format!("{base}.core-pending")).unwrap();
                    assert!(check_evidence(&path).is_err());
                    if kind != "raw" {
                        let reader = libewf_ffi::EwfReader::open(&path).unwrap();
                        assert_eq!(reader.acquisition_error_ranges().unwrap(), 3);
                        let mut actual = vec![0; expected.len()];
                        assert_eq!(reader.read_at(0, &mut actual).unwrap(), expected.len());
                        assert!(actual == expected);
                        assert!(reader
                            .verify_media_hash("sha256", |_, _| {})
                            .unwrap_err()
                            .to_string()
                            .contains("acquisition error"));
                    } else {
                        assert!(std::fs::read(&path).unwrap() == expected);
                    }
                }
            }
        }
    }

    #[test]
    fn access_failure_short_read_and_cancellation_never_fill() {
        for mode in ["denied", "short", "cancel", "log-error"] {
            let dir = tempfile::tempdir().unwrap();
            let base = dir.path().join("out").to_str().unwrap().to_owned();
            let mut m = device(&base, 512, &[0; 1024], &[(0, 99)], true);
            match mode {
                "denied" => {
                    m.file = Box::new(Disk {
                        data: Cursor::new(vec![0; 1024]),
                        width: 512,
                        faults: [(0, 99)].into(),
                        errno: 13,
                    })
                }
                "short" => m.file = Box::new(Cursor::new(vec![0; 512])),
                "log-error" => std::fs::create_dir(&m.map).unwrap(),
                _ => {}
            }
            let mut buf = vec![1; 1024];
            let result = m.read(0, &mut buf, &AtomicBool::new(mode == "cancel"), |_| {
                panic!("unexpected substitution")
            });
            assert!(result.is_err());
            assert_eq!(m.filled, 0);
        }
    }

    #[test]
    fn sustained_failure_stops_instead_of_filling_a_disconnected_disk() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("out").to_str().unwrap().to_owned();
        let mut bytes = vec![0; 512 * 130];
        let mut m = device(
            &base,
            512,
            &bytes,
            &(0..130).map(|n| (n, 99)).collect::<Vec<_>>(),
            true,
        );
        assert!(m
            .read(0, &mut bytes, &AtomicBool::new(false), |_| Ok(()))
            .is_err());
        assert_eq!((m.unreadable, m.filled), (129, 128));
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires a read-only disposable 16 MiB disk and its backing-file SHA-256"]
fn readonly_device_round_trip() {
    let path = std::env::var("CORE_TEST_DEVICE").unwrap();
    let expected = std::env::var("CORE_TEST_DIGEST").unwrap();
    assert_eq!(
        super::device::get_device_size(path.clone()).unwrap(),
        16 * 1024 * 1024
    );
    let out = tempfile::tempdir().unwrap();
    for kind in ["ewf", "raw"] {
        let opts = json!({"outputPath":out.path().join(kind),"sourcePaths":[path],"format":"encase6","segmentSize":4194304,"verifyAfterWrite":true});
        let digest = if kind == "ewf" {
            super::ewf_export::create_image(serde_json::from_value(opts).unwrap(), |_| {})
                .unwrap()
                .verified_sha256
        } else {
            super::raw_export::create_image(serde_json::from_value(opts).unwrap(), |_| {})
                .unwrap()
                .verified_sha256
        };
        eprintln!("{kind} reopened device image {path} SHA-256 {digest:?}");
        assert_eq!(digest.as_ref(), Some(&expected));
    }
}
