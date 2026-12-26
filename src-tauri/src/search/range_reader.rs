//! A seekable reader for document and mail parsers that take ownership of
//! their input. Cache frequently visited ranges such as B-tree or FAT pages.
//! Preserve I/O errors even when a parser treats a missing property as optional.
use crate::common::{read_range_fully, EvidenceByteSource, EvidenceSourceRef};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io::{self, Read, Seek, SeekFrom},
    rc::Rc,
    sync::Arc,
};

const WINDOW: usize = 64 * 1024;
const WINDOWS: usize = 32;
const MAX_RANGE: usize = 16 * 1024 * 1024;
const MAX_IO: u64 = 256 * 1024 * 1024;

// Archive readers may decompress the whole member on each read. Keep their
// previous limits and use a single cached member for those sources.
fn supports_ranges(source: &dyn EvidenceByteSource) -> bool {
    match source.source_ref() {
        EvidenceSourceRef::LocalFile { .. } => true,
        EvidenceSourceRef::ContainerEntry { container_type, .. }
        | EvidenceSourceRef::VfsEntry {
            container_type: Some(container_type),
            ..
        } => matches!(container_type.as_str(), "disk" | "e01" | "raw" | "ad1"),
        _ => false,
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub error: RefCell<Option<String>>,
    pub limited: Cell<bool>,
}

pub(crate) struct Reader {
    source: Arc<dyn EvidenceByteSource>,
    pub len: u64,
    position: u64,
    remaining: u64,
    window: u64,
    cache: VecDeque<(u64, Vec<u8>)>,
    pub state: Rc<State>,
}

impl Reader {
    pub fn new(source: Arc<dyn EvidenceByteSource>, len: u64, ext: &str) -> Option<Self> {
        let window = if supports_ranges(source.as_ref()) {
            WINDOW as u64
        } else {
            let limit = if matches!(ext, "pst" | "ost" | "msg") {
                64
            } else {
                10
            };
            if len > limit * 1024 * 1024 {
                return None;
            }
            len.max(1)
        };
        Some(Self {
            source,
            len,
            position: 0,
            remaining: MAX_IO,
            window,
            cache: VecDeque::new(),
            state: Rc::default(),
        })
    }

    /// Collect one bounded record. Read larger streams through Read + Seek.
    pub fn range(&mut self, offset: u64, size: usize) -> Option<Vec<u8>> {
        if size > MAX_RANGE {
            self.state.limited.set(true);
            return None;
        }
        if offset.checked_add(size as u64)? > self.len {
            return None;
        }
        self.position = offset;
        let mut bytes = vec![0; size];
        self.read_exact(&mut bytes).ok()?;
        Some(bytes)
    }

    fn load(&mut self, start: u64) -> io::Result<()> {
        if self.state.error.borrow().is_some() {
            return Err(io::Error::other("Evidence read failed"));
        }
        let size = self.window.min(self.len - start);
        let Some(left) = self.remaining.checked_sub(size) else {
            self.state.limited.set(true);
            return Err(io::Error::other("Source scan limit reached"));
        };
        self.remaining = left;
        let bytes = read_range_fully(self.source.as_ref(), start, size as usize).map_err(|e| {
            self.state.error.replace(Some(e.to_string()));
            io::Error::other(e)
        })?;
        if self.cache.len() == WINDOWS {
            self.cache.pop_back();
        }
        self.cache.push_front((start, bytes));
        Ok(())
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let start = self.position / self.window * self.window;
        match self.cache.iter().position(|(offset, _)| *offset == start) {
            Some(0) => (),
            Some(i) => {
                let window = self.cache.remove(i).expect("existing window");
                self.cache.push_front(window);
            }
            None => self.load(start)?,
        }
        let bytes = &self.cache[0].1[(self.position - start) as usize..];
        // A parser may reduce the logical end to exclude unallocated bytes
        // after we have already cached the first physical window.
        let n = (bytes.len().min(buf.len()) as u64).min(self.len - self.position) as usize;
        buf[..n].copy_from_slice(&bytes[..n]);
        self.position += n as u64;
        Ok(n)
    }
}

impl Seek for Reader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let position = match pos {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
            SeekFrom::Current(n) => self.position.checked_add_signed(n),
        };
        self.position = position.ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "Invalid evidence offset")
        })?;
        Ok(self.position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{EvidenceSourceResult, LocalFileByteSource};

    struct Source;
    impl EvidenceByteSource for Source {
        fn source_ref(&self) -> EvidenceSourceRef {
            EvidenceSourceRef::LocalFile {
                path: "mock.bin".into(),
            }
        }
        fn len(&self) -> EvidenceSourceResult<u64> {
            Ok(3 * WINDOW as u64)
        }
        fn read_range(&self, offset: u64, size: usize) -> EvidenceSourceResult<Vec<u8>> {
            assert!(size <= WINDOW);
            Ok(vec![(offset / WINDOW as u64) as u8; size.min(8192)])
        }
    }

    #[test]
    fn seek_read_and_reuse_across_cache_boundaries() {
        let mut source = Reader::new(Arc::new(Source), Source.len().unwrap(), "docx").unwrap();
        source.remaining = 2 * WINDOW as u64;
        assert_eq!(source.range(WINDOW as u64 - 2, 4).unwrap(), [0, 0, 1, 1]);
        assert_eq!(source.remaining, 0);
        source.rewind().unwrap();
        let mut buf = [0; 1];
        source.read_exact(&mut buf).unwrap();
        assert_eq!(buf, [0]);
        source.seek(SeekFrom::End(-(WINDOW as i64) - 1)).unwrap();
        source.read_exact(&mut buf).unwrap();
        assert_eq!(buf, [1]);
        assert!(!source.state.limited.get());
        assert!(source.read_exact(&mut buf).is_err());
        assert!(source.state.limited.get());
        assert!(source.state.error.take().is_none());
    }

    #[test]
    fn invalid_offsets_and_source_errors_are_distinct() {
        let mut source = Reader::new(Arc::new(LocalFileByteSource::new("")), 123, "pst").unwrap();
        assert!(source.range(u64::MAX, 2).is_none());
        assert!(source.seek(SeekFrom::Current(-1)).is_err());
        assert!(source.state.error.take().is_none());
        assert!(source.range(0, 2).is_none());
        assert!(source.state.error.take().is_some());
        assert!(!source.state.limited.get());
    }
}
