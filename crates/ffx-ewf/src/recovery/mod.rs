//! Read-only, record-based NTFS recovery for independently verified images.
mod ntfs;
mod scan;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
enum Source {
    Raw(File),
    Ewf(Box<crate::EwfHandle>),
}
struct Disk {
    input: Source,
    base: u64,
    length: u64,
}
impl Disk {
    fn open(format: &str, path: &str, partition: u32) -> Result<Self> {
        match format {
            "raw" if partition == 0 => {
                let f = File::open(path)?;
                Ok(Self {
                    base: 0,
                    length: f.metadata()?.len(),
                    input: Source::Raw(f),
                })
            }
            "e01" if partition > 0 && path.to_ascii_lowercase().ends_with(".e01") => {
                let vfs = crate::EwfVfs::open_filesystem(path)?;
                let (base, length) = vfs
                    .mounted_partitions()
                    .find(|(_, entry, _)| entry.number == partition)
                    .map(|(_, entry, _)| (entry.start_offset, entry.size))
                    .ok_or("Partition not mounted")?;
                drop(vfs);
                let ewf = crate::EwfHandle::open(path)?;
                if length == 0
                    || base
                        .checked_add(length)
                        .is_none_or(|v| v > ewf.get_media_size())
                {
                    return Err("Partition outside image".into());
                }
                Ok(Self {
                    base,
                    length,
                    input: Source::Ewf(Box::new(ewf)),
                })
            }
            _ => Err("Expected E01 with partition number or raw NTFS with partition 0".into()),
        }
    }
    fn read(&mut self, pos: u64, n: usize) -> Result<Vec<u8>> {
        if pos.checked_add(n as u64).is_none_or(|v| v > self.length) {
            return Err("Read outside volume".into());
        }
        let physical = self.base + pos;
        match &mut self.input {
            Source::Raw(file) => {
                let mut data = vec![0; n];
                file.seek(SeekFrom::Start(physical))?;
                file.read_exact(&mut data)?;
                Ok(data)
            }
            Source::Ewf(handle) => {
                let data = handle.read_at(physical, n)?;
                if data.len() != n {
                    return Err("Short EWF read".into());
                }
                Ok(data)
            }
        }
    }
}
fn sha(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}
// The desktop enables serde_json/preserve_order. Use the same key order
// as the standalone reader, including nested stream spans and filenames.
fn row(out: &mut File, mut value: Value) -> Result<()> {
    value.sort_all_objects();
    let mut data = serde_json::to_vec(&value)?;
    data.push(b'\n');
    out.write_all(&data)?;
    Ok(())
}

mod free;
mod index;
mod output;
mod records;

/// Run the CORE recovery command without starting the desktop application.
pub fn command(args: &[String]) -> Result<()> {
    if let [verb, root, anchor] = args {
        if verb == "verify" {
            output::verify(Path::new(root), anchor)?;
            println!("Recovery output matches the supplied manifest digest");
            return Ok(());
        }
    }
    let [format, path, partition, destination, query] = args else {
        return Err("Usage: (e01 IMAGE.E01 PARTITION | raw VOLUME 0) NEW_DIRECTORY UTF8_LITERAL | verify DIRECTORY MANIFEST_SHA256".into());
    };
    let number = partition.parse()?;
    let dest = Path::new(destination);
    if dest.try_exists()? || dest.symlink_metadata().is_ok() {
        return Err("Recovery destination already exists".into());
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = parent.canonicalize()?;
    if parent.starts_with(
        Path::new(path)
            .canonicalize()?
            .parent()
            .ok_or("Missing evidence parent")?,
    ) {
        return Err("Use a separate output directory outside the source folder".into());
    }
    let dest = parent.join(dest.file_name().ok_or("Invalid output directory")?);
    let _ = scan::Scanner::new(query.as_bytes())?;
    let before = output::baseline(format, path)?;
    let mut disk = Disk::open(format, path, number)?;
    let mut staging = tempfile::Builder::new();
    staging.prefix(".core-recovery-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staging.permissions(fs::Permissions::from_mode(0o700));
    }
    let staged = staging.tempdir_in(parent)?;
    let root = staged.path();
    fs::create_dir(root.join("objects"))?;
    let table = ntfs::Table::load(&mut disk)?;
    eprintln!("Loaded {} MFT slots", table.nodes.len());
    let records = records::inspect(&table, &mut disk, root)?;
    eprintln!("Record analysis {records}");
    let index = index::inspect(
        &table,
        &mut disk,
        &mut File::create_new(root.join("index.jsonl"))?,
    )?;
    eprintln!("Directory index analysis {index}");
    let free = free::inspect(&table, &mut disk, root, query.as_bytes())?;
    eprintln!("Unallocated scan {free}");
    let manifest = json!({"schema":"core.ntfs-recovery.v1","status":"analysis_complete","original_content_verified":false,
 "source_format":format,"source_files":before,"partition":number,"base":disk.base,"length":disk.length,"geometry":table.geometry,
 "mft_runs":table.mft_runs,"mft_sha256":table.mft_sha256,"mft_bitmap_sha256":sha(&table.slots),"bitmap_sha256":sha(&table.volume),
 "records":records,"index":index,"unallocated":free});
    drop(disk);
    if before != output::baseline(format, path)? {
        return Err("Source changed during recovery".into());
    }
    let anchor = output::publish(staged, &dest, manifest)?;
    println!("Recovery manifest SHA-256 {anchor}");
    Ok(())
}
