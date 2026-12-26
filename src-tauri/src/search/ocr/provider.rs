//! Core Graphics may retain a provider on the Vision queue after a timeout.
//! The context therefore owns the source and never borrows a caller's bytes.
use crate::common::{read_range_fully, EvidenceByteSource};
use std::{
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{Arc, Mutex},
};

const WINDOW: usize = 64 * 1024;

pub(super) struct Provider {
    source: Arc<dyn EvidenceByteSource>,
    size: u64,
    cached: Mutex<(u64, Vec<u8>)>,
    error: Mutex<Option<String>>,
}
impl Provider {
    pub fn new(source: Arc<dyn EvidenceByteSource>, size: u64) -> Arc<Self> {
        Arc::new(Self {
            source,
            size,
            cached: Default::default(),
            error: Default::default(),
        })
    }
    pub fn check(&self) -> Result<(), String> {
        match self
            .error
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
        {
            None => Ok(()),
            Some(reason) => Err(reason.clone()),
        }
    }

    // SAFETY: dst is writable for the count supplied by Core Graphics.
    unsafe fn copy(&self, mut at: u64, dst: *mut u8, count: usize) -> Result<usize, String> {
        let n = (self.size.saturating_sub(at)).min(count as u64) as usize;
        if n == 0 {
            return Ok(0);
        }
        self.check()?;
        let mut cache = self.cached.lock().map_err(|_| "PDF read interrupted")?;
        let mut done = 0;
        while done < n {
            let start = at / WINDOW as u64 * WINDOW as u64;
            if cache.0 != start || cache.1.is_empty() {
                let len = (self.size - start).min(WINDOW as u64) as usize;
                let data = read_range_fully(self.source.as_ref(), start, len)
                    .map_err(|e| format!("PDF read failed at byte {start}. {e}"))?;
                *cache = (start, data);
            }
            let bytes = &cache.1[(at - start) as usize..];
            let take = bytes.len().min(n - done);
            // SAFETY: n <= count and the cached source is separate from dst.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst.add(done), take) };
            at += take as u64;
            done += take;
        }
        Ok(done)
    }
}

pub(super) unsafe extern "C" fn read(
    info: *mut c_void,
    dst: *mut c_void,
    offset: i64,
    count: usize,
) -> usize {
    if offset < 0 || dst.is_null() || info.is_null() {
        return 0;
    }
    // SAFETY: the provider owns an Arc until the release callback.
    let provider = unsafe { &*info.cast::<Provider>() };
    let result = catch_unwind(AssertUnwindSafe(|| unsafe {
        provider.copy(offset as u64, dst.cast(), count)
    }));
    match result {
        Ok(Ok(n)) => n,
        error => {
            let message = match error {
                Ok(Err(e)) => e,
                _ => "PDF read interrupted".to_string(),
            };
            *provider.error.lock().unwrap_or_else(|p| p.into_inner()) = Some(message);
            0
        }
    }
}

pub(super) unsafe extern "C" fn release(info: *mut c_void) {
    // SAFETY: balances exactly one Arc::into_raw in Pdf::open.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        drop(unsafe { Arc::from_raw(info.cast::<Provider>()) })
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{EvidenceSourceRef, EvidenceSourceResult};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Sparse(AtomicUsize);
    const LEN: u64 = 768 * 1024 * 1024;
    impl EvidenceByteSource for Sparse {
        fn source_ref(&self) -> EvidenceSourceRef {
            EvidenceSourceRef::LocalFile {
                path: "sparse.pdf".into(),
            }
        }
        fn len(&self) -> EvidenceSourceResult<u64> {
            Ok(LEN)
        }
        fn read_range(&self, pos: u64, n: usize) -> EvidenceSourceResult<Vec<u8>> {
            assert!(n <= WINDOW);
            self.0.fetch_add(1, Ordering::Relaxed);
            // Zero before EOF is a source failure, never a blank page.
            if pos == WINDOW as u64 {
                return Ok(vec![]);
            }
            Ok((pos..pos + n as u64).map(|p| p as u8).collect())
        }
    }

    #[test]
    fn large_pdf_slices_are_bounded_cached_and_retain_the_first_read_error() {
        let source = Arc::new(Sparse(AtomicUsize::new(0)));
        let provider = Provider::new(source.clone(), LEN);
        let context = Arc::into_raw(provider.clone()).cast_mut().cast();
        let mut out = [0u8; 8];
        // SAFETY: the context has one reference and out lives through every read.
        unsafe {
            assert_eq!(read(context, out.as_mut_ptr().cast(), LEN as i64 - 4, 8), 4);
            assert_eq!(&out[..4], &[252, 253, 254, 255]);
            assert_eq!(read(context, out.as_mut_ptr().cast(), LEN as i64 - 8, 8), 8);
            assert_eq!(source.0.load(Ordering::Relaxed), 1);
            assert_eq!(
                read(context, out.as_mut_ptr().cast(), WINDOW as i64 - 4, 8),
                0
            );
            assert!(provider.check().unwrap_err().contains("65536"));
            assert_eq!(read(context, out.as_mut_ptr().cast(), 0, 8), 0);
            release(context);
        }
        assert_eq!(Arc::strong_count(&provider), 1);
    }
}
