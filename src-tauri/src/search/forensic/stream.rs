//! Range access shared by SQLite's pager and the EVTX parser. An I/O failure
//! stays distinct from an unsupported schema or an undecodable record.
use super::{Parsed, FAILED};
use crate::common::{read_range_fully, EvidenceByteSource};
use evtx::{EvtxFileHeader, EvtxParser, HeaderFlags, ParserSettings};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Mutex};

// The budget applies to bytes requested, not the largest offset. A sparse
// SQLite table may have a small leaf many GiB from the start of the database.
const MAX_IO: u64 = 256 * 1024 * 1024;
#[derive(Default)]
struct Budget {
    consumed: u64,
    error: Option<String>,
}

pub(super) struct Reader {
    source: Arc<dyn EvidenceByteSource>,
    pub size: u64,
    pos: u64,
    budget: Arc<Mutex<Budget>>,
}

pub(super) fn with_reader<T>(
    source: Arc<dyn EvidenceByteSource>,
    size: u64,
    parse: impl FnOnce(Reader) -> Parsed<T>,
) -> Result<Parsed<T>, String> {
    let budget = Arc::new(Mutex::new(Budget::default()));
    let reader = Reader {
        source,
        size,
        pos: 0,
        budget: budget.clone(),
    };
    let parsed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| parse(reader)))
        .unwrap_or(Err(FAILED));
    let mut state = budget.lock().unwrap();
    match state.error.take() {
        None if state.consumed > MAX_IO => Ok(Err("oversized")),
        Some(reason) => Err(reason),
        None => Ok(parsed),
    }
}

impl Reader {
    pub(super) fn range(&self, offset: u64, length: usize) -> io::Result<Vec<u8>> {
        {
            let mut state = self.budget.lock().unwrap();
            if state.error.is_some() {
                return Err(io::Error::other("An earlier read failed."));
            }
            state.consumed = state.consumed.saturating_add(length as u64);
            if state.consumed > MAX_IO {
                return Err(io::Error::other("Artifact scan budget exhausted."));
            }
        }
        read_range_fully(self.source.as_ref(), offset, length).map_err(|error| {
            self.budget.lock().unwrap().error = Some(error.to_string());
            io::Error::other(error)
        })
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.size.saturating_sub(self.pos).min(buf.len() as u64) as usize;
        if n > 0 {
            buf[..n].copy_from_slice(&self.range(self.pos, n)?);
            self.pos += n as u64;
        }
        Ok(n)
    }
}

fn seek_target(pos: SeekFrom, current: u64, len: u64) -> io::Result<u64> {
    match pos {
        SeekFrom::Start(n) => Some(n),
        SeekFrom::End(n) => len.checked_add_signed(n),
        SeekFrom::Current(n) => current.checked_add_signed(n),
    }
    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid evidence offset"))
}

impl Seek for Reader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.pos = seek_target(pos, self.pos, self.size)?;
        Ok(self.pos)
    }
}

// Restrict parsing to live chunks in clean, non-wrapped logs. A simple
// Read::take would still expose preallocated bytes through SeekFrom::End.
struct EventLog<R> {
    inner: R,
    end: u64,
    pos: u64,
}

impl<R: Read> Read for EventLog<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.end.saturating_sub(self.pos).min(buf.len() as u64) as usize;
        if n == 0 {
            return Ok(0);
        }
        let n = self.inner.read(&mut buf[..n])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl<R: Seek> Seek for EventLog<R> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let target = seek_target(pos, self.pos, self.end)?;
        self.pos = self.inner.seek(SeekFrom::Start(target))?;
        Ok(self.pos)
    }
}

pub(super) fn events(
    mut reader: impl Read + Seek,
    separate_attributes: bool,
) -> Parsed<(EvtxParser<impl Read + Seek>, Option<&'static str>)> {
    let size = reader.seek(SeekFrom::End(0)).map_err(|_| FAILED)?;
    reader.rewind().map_err(|_| FAILED)?;
    let header = EvtxFileHeader::from_stream(&mut reader).map_err(|_| FAILED)?;
    let declared = u64::from(header.chunk_count);
    let end = 4096 + declared * 65536;
    let clean = header.validate_checksum()
        && !header.flags.contains(HeaderFlags::DIRTY)
        && header.header_block_size == 4096;
    let (end, note) = if clean
        && header.first_chunk_number == 0
        && header.last_chunk_number.checked_add(1) == Some(declared)
        && end < size
    {
        (
            end,
            Some("Unused space after the declared event chunks was excluded."),
        )
    } else {
        let note = (!clean || end > size).then_some("The log header is dirty, inconsistent or incomplete. Treat the displayed records as a partial sample.");
        (size, note)
    };
    // Cap the chunk-header walk even for a maliciously large declared size.
    if end > 4096 + 65536 * 65536_u64 {
        return Err("oversized");
    }
    reader.rewind().map_err(|_| FAILED)?;
    let settings = ParserSettings::default()
        .validate_checksums(true)
        .recover_records(false)
        .separate_json_attributes(separate_attributes);
    let parser = EvtxParser::from_read_seek(EventLog {
        inner: reader,
        end,
        pos: 0,
    })
    .map_err(|_| FAILED)?
    .with_configuration(settings);
    Ok((parser, note))
}
