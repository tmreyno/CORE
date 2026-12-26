//! Forensic observations from a single EWF volume. Keep these separate from
//! examiner activity. A matching time alone never establishes causation.
mod events;
mod export;
mod registry;
mod scan;
mod sql;

use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use tempfile::NamedTempFile;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Emit<'a> = dyn FnMut(i64, &str, &str, &str) -> std::result::Result<(), String> + 'a;
const LIMIT: i64 = 2_650_467_744_000_000_000; // exclusive, 100ns since 1601-01-01 UTC
const SCOPE: &str = "Live NTFS directory entries and mapped primary Registry, EVTX and browser observations. No deleted records, slack, reparse traversal or transaction-log recovery. Times are source assertions. Coincidence, clock inversion and SI/FN differences do not prove causation or manipulation.";

fn hash(path: &Path) -> Result<String> {
    let mut sha = Sha256::new();
    std::io::copy(&mut File::open(path)?, &mut sha)?;
    Ok(hex::encode(sha.finalize()))
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

// Keep the payload and any SQLite journals in one private directory. A
// failed write can otherwise strand a journal beside the chosen output.
fn private_dir(dest: &Path) -> Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(".core-timeline-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    Ok(builder.tempdir_in(parent(dest))?)
}

/// Publish only after the entire operation and its final flush succeed. Never
/// truncate a selected file, including aliases or links to source evidence.
fn publish(dest: &Path, build: impl FnOnce(&mut NamedTempFile) -> Result<()>) -> Result<()> {
    if dest.try_exists()? {
        return Err("Output already exists".into());
    }
    let scratch = private_dir(dest)?;
    let mut temp = NamedTempFile::new_in(scratch.path())?;
    build(&mut temp)?;
    temp.as_file().sync_all()?;
    let digest = hash(temp.path())?;
    temp.persist_noclobber(dest)?;
    println!("SHA-256 {digest}");
    Ok(())
}

fn index(dir: &Path, receipt: &scan::Receipt, dest: &Path) -> Result<()> {
    publish(dest, |file| {
        let mut db = Connection::open(file.path())?;
        db.execute_batch(
            "PRAGMA cache_size=-131072; PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;",
        )?;
        let tx = db.transaction()?;
        tx.execute_batch("
        CREATE TABLE sources(
            id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, parent INTEGER NOT NULL,
            mft INTEGER NOT NULL, seq INTEGER NOT NULL, family TEXT NOT NULL, sha256 TEXT NOT NULL,
            companions TEXT NOT NULL, si_fn_difference INTEGER NOT NULL,
            modified_before_creation INTEGER NOT NULL, caveats TEXT NOT NULL);
        CREATE TABLE events(
            id INTEGER PRIMARY KEY, ticks INTEGER NOT NULL CHECK(ticks > 0 AND ticks < 2650467744000000000),
            source INTEGER NOT NULL REFERENCES sources(id), kind TEXT NOT NULL,
            record TEXT NOT NULL, detail TEXT NOT NULL);
        CREATE TABLE manifest(version INTEGER, evidence_id TEXT, segments TEXT, sources INTEGER, observations INTEGER);
        ")?;
        let mut stream = Sha256::new();
        let mut sources = 0i64;
        let mut observations = 0i64;
        {
            let mut src = tx.prepare("INSERT INTO sources VALUES(?,?,?,?,?,?,?,?,?,?,?)")?;
            let mut add = tx
                .prepare("INSERT INTO events(ticks,source,kind,record,detail) VALUES(?,?,?,?,?)")?;
            let mut warn = tx.prepare("UPDATE sources SET caveats=? WHERE id=?")?;
            // Hash the scanner's exact bytes, including line endings. Rebuilding
            // newlines here would conceal a truncated or rewritten inventory.
            let mut inventory = BufReader::new(File::open(dir.join("sources"))?);
            let mut line = Vec::new();
            loop {
                line.clear();
                if inventory.read_until(b'\n', &mut line)? == 0 {
                    break;
                }
                stream.update(&line);
                let s: scan::Source = serde_json::from_slice(&line)?;
                sources += 1;
                let valid = |v: u64| (1..LIMIT as u64).contains(&v);
                let differs = match (s.si, s.name) {
                    (Some(si), Some(n)) => si
                        .iter()
                        .zip(n)
                        .any(|(&a, b)| valid(a) && valid(b) && a != b),
                    _ => false,
                };
                let inversion =
                    s.si.is_some_and(|si| valid(si[0]) && valid(si[1]) && si[1] < si[0]);
                let companions = serde_json::to_string(&s.sidecars)?;
                src.execute(params![
                    sources, s.path, s.parent, s.mft, s.seq, s.family, s.digest, companions,
                    differs, inversion, ""
                ])?;
                let mut emit = |ticks: i64, kind: &str, record: &str, detail: &str| {
                    add.execute(params![ticks, sources, kind, record, detail])
                        .map_err(|e| e.to_string())?;
                    observations += 1;
                    Ok::<(), String>(())
                };
                let mut notes = Vec::new();
                for (attr, fields, kinds) in [
                    (
                        "$STANDARD_INFORMATION",
                        s.si,
                        [
                            "ntfs.si.created",
                            "ntfs.si.modified",
                            "ntfs.si.accessed",
                            "ntfs.si.changed",
                        ],
                    ),
                    (
                        "$FILE_NAME",
                        s.name,
                        [
                            "ntfs.fn.created",
                            "ntfs.fn.modified",
                            "ntfs.fn.accessed",
                            "ntfs.fn.changed",
                        ],
                    ),
                ] {
                    if let Some(values) = fields {
                        for (v, k) in values.into_iter().zip(kinds) {
                            if valid(v) {
                                emit(v as i64, k, attr, "")?;
                            } else {
                                notes.push(format!("Unavailable {k} (raw {v})"));
                            }
                        }
                    } else {
                        notes.push(format!("Missing {attr}"));
                    }
                }
                if !s.family.is_empty() {
                    let path = dir.join(sources.to_string());
                    if hash(&path)? != s.digest {
                        return Err("Staged artifact digest mismatch".into());
                    }
                    if s.family == "sqlite" {
                        // The snapshot reader discovers companions by suffix.
                        // Refuse unlisted files as well as missing or changed ones.
                        let mut checked = 0;
                        for suffix in ["-wal", "-journal"] {
                            let name = format!("{}{suffix}", s.path);
                            let companion = dir.join(format!("{sources}{suffix}"));
                            if let Some((_, expected)) = s
                                .sidecars
                                .iter()
                                .find(|(p, _)| p.eq_ignore_ascii_case(&name))
                            {
                                if hash(&companion)? != *expected {
                                    return Err("Staged sidecar digest mismatch".into());
                                }
                                checked += 1;
                            } else if companion.try_exists()? {
                                return Err("Unlisted SQLite sidecar".into());
                            }
                        }
                        if checked != s.sidecars.len() {
                            return Err("Invalid or duplicate SQLite sidecar".into());
                        }
                    }
                    // Late decoder or writer errors abort the entire transaction.
                    let issues = match s.family.as_str() {
                        "evtx" => events::collect(&path, &mut emit),
                        "registry" => registry::collect(&path, &mut emit),
                        "sqlite" => sql::collect(&path, &mut emit),
                        _ => return Err("Unknown artifact family".into()),
                    }
                    .map_err(|e| format!("{} MFT {}: {e}", s.family, s.mft))?;
                    notes.extend(issues);
                }
                if !notes.is_empty() {
                    warn.execute(params![notes.join(" | "), sources])?;
                }
                if sources % 100000 == 0 {
                    eprintln!("Indexed {sources} sources, {observations} observations");
                }
            }
        }
        if sources != receipt.count || hex::encode(stream.finalize()) != receipt.digest {
            return Err("Staged NTFS inventory changed or truncated".into());
        }
        if sources == 0 || observations == 0 {
            return Err("No timed observations".into());
        }
        // The same source field must never be counted twice, even if times
        // disagree. Distinct fields and distinct source records survive ties.
        tx.execute_batch(
            "CREATE UNIQUE INDEX provenance ON events(source,kind,record);
            CREATE INDEX chronological ON events(ticks,id);",
        )?;
        let encoded = serde_json::to_string(&receipt.segments)?;
        let evidence_id = hex::encode(Sha256::digest(encoded.as_bytes()));
        tx.execute(
            "INSERT INTO manifest VALUES(1,?1,?2,?3,?4)",
            params![evidence_id, encoded, sources, observations],
        )?;
        tx.commit()?;
        db.close().map_err(|(_, err)| err)?;
        Ok(())
    })
}

fn run(args: &[String]) -> Result<()> {
    match args {
        [op, image, volume, dest] if op == "build" => {
            let dest = Path::new(dest);
            if dest.try_exists()? {
                return Err("Output already exists".into());
            }
            if parent(dest).canonicalize()? == parent(&Path::new(image).canonicalize()?) {
                return Err("Choose an output directory separate from the evidence".into());
            }
            let tmp = private_dir(dest)?;
            let receipt = scan::walk(image, volume, tmp.path())?;
            index(tmp.path(), &receipt, dest)
        }
        [op, db, digest, dest, options @ ..] if op == "export" => {
            export::write(Path::new(db), digest, Path::new(dest), options)
        }
        _ => Err(concat!(
            "Use --evidence-timeline build IMAGE.E01 /PartitionN_NTFS NEW.db or ",
            "--evidence-timeline export DB SHA256 NEW.csv|NEW.json|NEW.report.json ",
            "[--start RFC3339 --end RFC3339 --zone IANA --kind KIND --anchor ID --radius-ms INTEGER]"
        ).into()),
    }
}

pub fn command(args: &[String]) -> std::result::Result<(), String> {
    run(args).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
