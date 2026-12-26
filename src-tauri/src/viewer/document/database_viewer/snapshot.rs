//! Open SQLite only on a private copy. Even a read-only SQLite connection can
//! create or update the shared memory index of a WAL beside the database.
use super::{DocumentError, DocumentResult, MAX_DATABASE_PREVIEW_BYTES};
use crate::commands::hash::{open_hash_source, HashSourceInput};
use crate::common::{
    read_range_fully, EvidenceByteSource, EvidenceSourceRef, LocalFileByteSource, VfsError,
};
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub(crate) struct DatabaseSnapshot {
    pub conn: Connection,
    pub source_id: String,
    pub size: u64,
    pub sha256: String,
    pub wal_status: String,
    pub wal_sha256: Option<String>,
    pub journal_sha256: Option<String>,
    // Drop the connection before removing the database and any rebuilt SHM.
    _directory: tempfile::TempDir,
}

fn parse(e: impl std::fmt::Display) -> DocumentError {
    DocumentError::Parse(e.to_string())
}

fn copy_exact(src: &dyn EvidenceByteSource, path: &Path, size: u64) -> DocumentResult<String> {
    if size > MAX_DATABASE_PREVIEW_BYTES {
        return Err(parse(format!(
            "Database file too large for preview: {size} bytes"
        )));
    }
    let mut out = File::create_new(path)?;
    let mut hash = Sha256::new();
    let mut offset = 0;
    while offset < size {
        let n = (size - offset).min(1024 * 1024) as usize;
        let block = read_range_fully(src, offset, n).map_err(parse)?;
        out.write_all(&block)?;
        hash.update(&block);
        offset += n as u64;
    }
    if src.len().map_err(parse)? != size {
        return Err(parse("SQLite source length changed during read"));
    }
    out.flush()?;
    Ok(hex::encode(hash.finalize()))
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn local_sidecar(path: &Path, suffix: &str) -> DocumentResult<Option<Box<dyn EvidenceByteSource>>> {
    let path = sibling(path, suffix);
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() => Ok(Some(Box::new(LocalFileByteSource::new(path)))),
        Ok(_) => Err(parse("SQLite sidecar is not a regular file")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl DatabaseSnapshot {
    pub fn snapshot_id(&self) -> String {
        format!(
            "{}:{}:{}",
            self.sha256,
            self.wal_sha256.as_deref().unwrap_or("absent"),
            self.journal_sha256.as_deref().unwrap_or("absent")
        )
    }

    pub fn local(path: &Path) -> DocumentResult<Self> {
        super::ensure_database_preview_size_allowed(path)?;
        let src = LocalFileByteSource::new(path);
        Self::stage(&src, true, |suffix| local_sidecar(path, suffix))
    }

    pub fn from_input(input: &HashSourceInput) -> DocumentResult<Self> {
        let src = open_hash_source(input).map_err(parse)?;
        if input
            .size
            .is_some_and(|size| size != 0 && src.len().ok() != Some(size))
        {
            return Err(parse("SQLite source size differs from inventory"));
        }
        match src.source_ref() {
            EvidenceSourceRef::LocalFile { path } => Self::local(Path::new(&path)),
            EvidenceSourceRef::VfsEntry {
                container_path,
                entry_path,
                container_type: Some(kind),
            } if ["e01", "ewf", "ex01", "encase"]
                .iter()
                .any(|s| kind.to_lowercase().contains(s)) =>
            {
                let vfs =
                    crate::containers::open_cached_ewf_vfs(&container_path, &entry_path, &kind)
                        .map_err(parse)?;
                Self::stage(src.as_ref(), true, |suffix| {
                    let sidecar = format!("{entry_path}{suffix}");
                    match vfs.getattr(&sidecar) {
                        Ok(a) if !a.is_directory => {
                            Ok(Some(Box::new(crate::common::VfsEntryByteSource::new(
                                vfs.clone(),
                                container_path.clone(),
                                sidecar,
                                Some(kind.clone()),
                            ))))
                        }
                        Ok(_) => Err(parse("SQLite sidecar is a directory")),
                        Err(VfsError::NotFound(_)) => Ok(None),
                        Err(e) => Err(parse(e)),
                    }
                })
            }
            _ => Self::stage(src.as_ref(), false, |_| Ok(None)),
        }
    }

    fn stage(
        src: &dyn EvidenceByteSource,
        can_check: bool,
        sidecar: impl Fn(&str) -> DocumentResult<Option<Box<dyn EvidenceByteSource>>>,
    ) -> DocumentResult<Self> {
        let directory = tempfile::Builder::new().prefix("core-db-").tempdir()?;
        let path = directory.path().join("snapshot.sqlite");
        let size = src.len().map_err(parse)?;
        if size < 100 {
            return Err(parse("SQLite header missing or truncated"));
        }
        let sha256 = copy_exact(src, &path, size)?;
        let mut header = [0; 100];
        File::open(&path)?.read_exact(&mut header)?;
        if !header.starts_with(b"SQLite format 3\0") {
            return Err(parse("Invalid SQLite format header"));
        }
        let page_size = match u16::from_be_bytes([header[16], header[17]]) {
            1 => 65536,
            n if n >= 512 && n.is_power_of_two() => n as u32,
            _ => return Err(parse("Invalid SQLite page size")),
        };
        if size % u64::from(page_size) != 0 {
            return Err(parse("Incomplete SQLite page"));
        }
        let wal_mode = header[18..20] == [2, 2];
        if !can_check && wal_mode {
            return Err(parse("WAL sidecar lookup unsupported for this source. Extract the database and its sidecars together."));
        }
        // A persistent rollback journal can contain pages after SQLite
        // invalidates its header. Keep it with the private, read-only
        // snapshot. Never use it for recovery or expose its obsolete rows.
        let mut journal_sha256 = None;
        if let Some(journal) = sidecar("-journal")? {
            let len = journal.len().map_err(parse)?;
            if len > 0 {
                let copy = sibling(&path, "-journal");
                journal_sha256 = Some(copy_exact(journal.as_ref(), &copy, len)?);
                if wal_mode {
                    return Err(parse("SQLite rollback journal conflicts with WAL mode"));
                }
                check_inactive_journal(&copy, len, page_size, size)?;
            }
        }
        let mut wal_sha256 = None;
        let mut committed_pages = None;
        let wal_status = match sidecar("-wal")? {
            None if !can_check => "sidecars unchecked, main database only".into(),
            None if wal_mode => "no WAL present, main database only".into(),
            None => "absent".into(),
            Some(wal) => {
                let len = wal.len().map_err(parse)?;
                let copy = sibling(&path, "-wal");
                wal_sha256 = Some(copy_exact(wal.as_ref(), &copy, len)?);
                if len == 0 {
                    "empty".into()
                } else {
                    if !wal_mode {
                        return Err(parse("WAL sidecar conflicts with main database mode"));
                    }
                    let info = validate_wal(&copy, page_size)?;
                    committed_pages = info.pages;
                    info.summary
                }
            }
        };
        let conn = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(parse)?;
        conn.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;")
            .map_err(parse)?;
        if let Some(expected) = committed_pages {
            let pages: u32 = conn
                .query_row("PRAGMA page_count", [], |r| r.get(0))
                .map_err(parse)?;
            if pages != expected {
                return Err(parse("SQLite did not apply the last WAL commit"));
            }
        }
        Ok(Self {
            conn,
            source_id: src.source_ref().display_id(),
            size,
            sha256,
            wal_status,
            wal_sha256,
            journal_sha256,
            _directory: directory,
        })
    }
}

struct WalInfo {
    pages: Option<u32>,
    summary: String,
}

// SQLite normally stops silently at the first bad frame. Explicitly validate
// the active WAL generation and distinguish a reused WAL's earlier tail.
fn validate_wal(path: &Path, page: u32) -> DocumentResult<WalInfo> {
    let mut f = std::io::BufReader::new(File::open(path)?);
    let length = f.get_ref().metadata()?.len();
    let mut h = [0; 32];
    f.read_exact(&mut h)
        .map_err(|_| parse("Truncated WAL header"))?;
    let be = |b: &[u8]| u32::from_be_bytes(b[..4].try_into().unwrap());
    let little = match be(&h) {
        0x377f0682 => true,
        0x377f0683 => false,
        _ => return Err(parse("Invalid WAL signature")),
    };
    if be(&h[4..]) != 3007000 || be(&h[8..]) != page {
        return Err(parse("Incompatible WAL header"));
    }
    let word = |b: &[u8]| if little { be(b).swap_bytes() } else { be(b) };
    let mut state = (0u32, 0u32);
    let advance = |s: &mut (u32, u32), b: &[u8]| {
        for pair in b.as_chunks::<8>().0 {
            s.0 = s.0.wrapping_add(word(pair)).wrapping_add(s.1);
            s.1 = s.1.wrapping_add(word(&pair[4..])).wrapping_add(s.0);
        }
    };
    advance(&mut state, &h[..24]);
    if state != (be(&h[24..]), be(&h[28..])) {
        return Err(parse("WAL header checksum mismatch"));
    }
    let mut frame = vec![0; page as usize + 24];
    let mut valid = 0;
    let mut committed = 0;
    let mut pages = None;
    let mut remaining = length - 32;
    while remaining > 0 {
        if remaining < frame.len() as u64 {
            return Err(parse("Truncated active WAL frame"));
        }
        f.read_exact(&mut frame)?;
        if frame[8..16] != h[16..24] {
            if committed == 0 || valid != committed {
                return Err(parse("Unexpected WAL salt change"));
            }
            break;
        }
        if be(&frame) == 0 {
            return Err(parse("WAL frame has no page number"));
        }
        advance(&mut state, &frame[..8]);
        advance(&mut state, &frame[24..]);
        if state != (be(&frame[16..]), be(&frame[20..])) {
            return Err(parse("WAL frame checksum mismatch"));
        }
        valid += 1;
        remaining -= frame.len() as u64;
        let p = be(&frame[4..]);
        if p != 0 {
            pages = Some(p);
            committed = valid;
        }
    }
    Ok(WalInfo{pages,summary:format!("{committed} frames through last commit, {} uncommitted frames, {remaining} bytes after salt change",valid-committed)})
}

// SQLite treats a zero initial byte as non-hot. For forensic use, require
// the invalidated magic and page count as well as a consistent layout.
// Unknown, incomplete, or potentially hot journals require separate review.
fn check_inactive_journal(path: &Path, len: u64, page: u32, main: u64) -> DocumentResult<()> {
    let mut h = [0u8; 28];
    File::open(path)?
        .read_exact(&mut h)
        .map_err(|_| parse("Truncated SQLite rollback journal"))?;
    let pages = u32::from_be_bytes(h[16..20].try_into().unwrap());
    let sector = u32::from_be_bytes(h[20..24].try_into().unwrap());
    let stored_page = u32::from_be_bytes(h[24..28].try_into().unwrap());
    let cleared = h == [0; 28] && len >= 512;
    let invalidated = h[..12] == [0; 12]
        && (512..=65536).contains(&sector)
        && sector.is_power_of_two()
        && stored_page == page
        && u64::from(pages) * u64::from(page) == main
        && len >= u64::from(sector)
        && (len - u64::from(sector)).is_multiple_of(u64::from(page + 8));
    if !cleared && !invalidated {
        return Err(parse(
            "SQLite rollback journal requires separate recovery or review",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_snapshot_applies_committed_wal_and_rejects_damaged_frames() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("live.db");
        let conn = Connection::open(&live).unwrap();
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
             CREATE TABLE evidence(value TEXT); INSERT INTO evidence VALUES ('in WAL');",
        )
        .unwrap();
        // Preserve a detached main database and its WAL without a shared-memory file.
        let path = dir.path().join("evidence.db");
        let wal = sibling(&path, "-wal");
        let main = fs::read(&live).unwrap();
        let mut frames = fs::read(sibling(&live, "-wal")).unwrap();
        drop(conn);
        fs::write(&path, &main).unwrap();
        fs::write(&wal, &frames).unwrap();
        let view = DatabaseSnapshot::local(&path).unwrap();
        assert_eq!(view.wal_sha256, Some(hex::encode(Sha256::digest(&frames))));
        assert_eq!(
            view.conn
                .query_row("SELECT value FROM evidence", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "in WAL"
        );
        drop(view);
        assert_eq!(fs::read(&path).unwrap(), main);
        assert_eq!(fs::read(&wal).unwrap(), frames);
        assert!(!sibling(&path, "-shm").exists());

        *frames.last_mut().unwrap() ^= 1;
        fs::write(&wal, &frames).unwrap();
        assert!(DatabaseSnapshot::local(&path).is_err());
        fs::write(&wal, &frames[..frames.len() - 1]).unwrap();
        assert!(DatabaseSnapshot::local(&path).is_err());
    }

    #[test]
    fn inactive_journal_is_preserved_and_never_confused_with_a_hot_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Example.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA page_size=4096;CREATE TABLE t(x);INSERT INTO t VALUES (1);")
            .unwrap();
        drop(conn);
        let original = DatabaseSnapshot::local(&path).unwrap().snapshot_id();
        let journal = sibling(&path, "-journal");
        let mut b = vec![0u8; 512 + 4096 + 8];
        b[12] = 11;
        b[16..20].copy_from_slice(&2u32.to_be_bytes());
        b[20..24].copy_from_slice(&512u32.to_be_bytes());
        b[24..28].copy_from_slice(&4096u32.to_be_bytes());
        fs::write(&journal, &b).unwrap();
        let view = DatabaseSnapshot::local(&path).unwrap();
        assert_ne!(view.snapshot_id(), original);
        assert_eq!(view.journal_sha256, Some(hex::encode(Sha256::digest(&b))));
        assert_eq!(
            view.conn
                .query_row("select count(*) from t", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            1
        );
        assert_eq!(fs::read(&journal).unwrap(), b);
        b[..8].copy_from_slice(&[0xd9, 0xd5, 5, 0xf9, 0x20, 0xa1, 0x63, 0xd7]);
        fs::write(&journal, &b).unwrap();
        assert!(DatabaseSnapshot::local(&path).is_err());
        assert_eq!(fs::read(&journal).unwrap(), b);
        b[0] = 0;
        fs::write(&journal, &b).unwrap();
        assert!(DatabaseSnapshot::local(&path).is_err());
        fs::write(&journal, &b[..24]).unwrap();
        assert!(DatabaseSnapshot::local(&path).is_err());
    }
}
