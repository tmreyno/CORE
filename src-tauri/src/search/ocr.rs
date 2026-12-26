//! OCR reads only the evidence bytes supplied by the indexer. Even a
//! successful read covers a bounded sample and is never authoritative text.

#[cfg(feature = "flavor-review")]
mod cache;
#[cfg(feature = "flavor-review")]
mod pages;
#[cfg(feature = "flavor-review")]
pub use pages::*;

pub fn cache_path(index_dir: &std::path::Path) -> std::path::PathBuf {
    // macOS aliases /var and /tmp. Resolve only the already-open index so
    // SQLite's NOFOLLOW option can still reject any linked cache children.
    index_dir
        .canonicalize()
        .unwrap_or_else(|_| index_dir.to_owned())
        .join("recognition")
        .join("pages.sqlite3")
}

pub(super) fn supports(ext: &str) -> bool {
    matches!(
        ext,
        "png" | "jpg" | "jpeg" | "tif" | "tiff" | "bmp" | "gif" | "webp" | "heic" | "heif" | "pdf"
    )
}

pub(super) fn extract(bytes: &[u8], ext: &str) -> (String, &'static str) {
    if !supports(ext) || bytes.is_empty() {
        return (String::new(), "unsupported");
    }
    if bytes.len() > 10 * 1024 * 1024 {
        return (String::new(), "oversized");
    }
    #[cfg(all(target_os = "macos", core_macos_ocr))]
    {
        let pages = match ext {
            "pdf" => 0,
            "tiff" | "tif" => 3,
            _ => 1,
        };
        vision::read(bytes, pages)
    }
    #[cfg(not(all(target_os = "macos", core_macos_ocr)))]
    (String::new(), "ocr_unavailable")
}

#[cfg(all(target_os = "macos", core_macos_ocr))]
mod provider;

pub(super) const MAX_PDF_BYTES: u64 = 1024 * 1024 * 1024;

#[cfg(all(target_os = "macos", core_macos_ocr))]
pub(super) fn sample_pdf(
    source: std::sync::Arc<dyn crate::common::EvidenceByteSource>,
    size: u64,
) -> Result<(String, &'static str), String> {
    if size > MAX_PDF_BYTES {
        return Ok((String::new(), "oversized"));
    }
    let pdf = match vision::Pdf::open(source, size) {
        Ok(pdf) => pdf,
        Err(e) if e == "encrypted" || e == "failed" => {
            return Ok((
                String::new(),
                if e == "encrypted" {
                    "encrypted"
                } else {
                    "failed"
                },
            ));
        }
        Err(e) => return Err(e),
    };
    let mut text = String::new();
    let mut status = "ocr_empty";
    for page in 1..=pdf.count.min(3) {
        let (part, result) = pdf.page(page)?;
        if !part.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&part);
        } else if result != "ocr_empty" {
            status = result;
        }
    }
    if !text.is_empty() {
        status = "ocr";
    }
    Ok((text, status))
}

#[cfg(all(target_os = "macos", core_macos_ocr))]
mod vision {
    use super::provider::{self, Provider};
    use crate::common::EvidenceByteSource;
    use std::ffi::c_void;
    use std::sync::Arc;
    use std::sync::Mutex;

    unsafe extern "C" {
        fn core_vision_open_provider(
            info: *mut c_void,
            length: i64,
            pages: *mut i32,
            read: unsafe extern "C" fn(*mut c_void, *mut c_void, i64, usize) -> usize,
            release: unsafe extern "C" fn(*mut c_void),
        ) -> *mut c_void;
        fn CGPDFDocumentRelease(document: *mut c_void);
        fn core_vision_page(document: *mut c_void, page: i32, out: *mut u8, capacity: usize)
            -> i32;
        fn core_vision_read(
            data: *const u8,
            length: usize,
            pages: i32,
            out: *mut u8,
            capacity: usize,
        ) -> i32;
    }

    // The disk image indexer processes multiple entries in parallel. Do not
    // allow a batch of scans to allocate concurrent full-sized image buffers.
    static GATE: Mutex<()> = Mutex::new(());

    pub(super) struct Pdf {
        document: std::ptr::NonNull<c_void>,
        provider: Arc<Provider>,
        pub count: u32,
    }

    impl Pdf {
        pub fn open(source: Arc<dyn EvidenceByteSource>, size: u64) -> Result<Self, String> {
            let provider = Provider::new(source, size);
            let info = Arc::into_raw(provider.clone()).cast_mut().cast();
            let mut count = 0;
            // SAFETY: the bridge takes one owned Arc and releases it on both
            // failure and final release. Count is only written during open.
            let ptr = unsafe {
                core_vision_open_provider(
                    info,
                    size as i64,
                    &mut count,
                    provider::read,
                    provider::release,
                )
            };
            let Some(document) = std::ptr::NonNull::new(ptr) else {
                provider.check()?;
                return Err(if count == -3 { "encrypted" } else { "failed" }.into());
            };
            let result = Self {
                document,
                provider,
                count: count as u32,
            };
            result.provider.check()?;
            Ok(result)
        }

        pub fn page(&self, page: u32) -> Result<(String, &'static str), String> {
            if page == 0 || page > self.count {
                return Ok((String::new(), "ocr_failed"));
            }
            let _gate = GATE.lock().unwrap_or_else(|e| e.into_inner());
            let mut output = vec![0; 64 * 1024];
            // SAFETY: the native operation retains the document until its
            // worker finishes, and writes only before the function returns.
            let result = unsafe {
                core_vision_page(
                    self.document.as_ptr(),
                    page as i32,
                    output.as_mut_ptr(),
                    output.len(),
                )
            };
            self.provider.check()?;
            Ok(decode(output, result))
        }
    }

    impl Drop for Pdf {
        fn drop(&mut self) {
            // SAFETY: each successful open transfers one reference.
            unsafe { CGPDFDocumentRelease(self.document.as_ptr()) }
        }
    }

    pub(super) fn read(bytes: &[u8], pages: i32) -> (String, &'static str) {
        let _gate = GATE.lock().unwrap_or_else(|e| e.into_inner());
        let mut output = vec![0u8; 256 * 1024];
        // SAFETY: the bridge copies the input before dispatch, writes at most
        // capacity bytes on the calling thread, and retains neither pointer.
        let result = unsafe {
            core_vision_read(
                bytes.as_ptr(),
                bytes.len(),
                pages,
                output.as_mut_ptr(),
                output.len(),
            )
        };
        decode(output, result)
    }

    fn decode(mut output: Vec<u8>, result: i32) -> (String, &'static str) {
        match result {
            0 => (String::new(), "ocr_empty"),
            -2 => (String::new(), "ocr_skipped"),
            -3 => (String::new(), "encrypted"),
            -4 => (String::new(), "oversized"),
            -5 => (String::new(), "ocr_unavailable"),
            n if n > 0 && (n as usize) <= output.len() => {
                output.truncate(n as usize);
                match String::from_utf8(output) {
                    Ok(text) if !text.trim().is_empty() => (text, "ocr"),
                    Ok(_) => (String::new(), "ocr_empty"),
                    Err(_) => (String::new(), "ocr_failed"),
                }
            }
            _ => (String::new(), "ocr_failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_non_images_and_unbounded_input() {
        assert_eq!(extract(b"abc", "bin").1, "unsupported");
        assert_eq!(extract(&[], "jpg").1, "unsupported");
        assert_eq!(
            extract(&vec![0; 10 * 1024 * 1024 + 1], "pdf").1,
            "oversized"
        );
    }

    #[cfg(not(all(target_os = "macos", core_macos_ocr)))]
    #[test]
    fn missing_recognizer_never_claims_a_successful_empty_scan() {
        for ext in ["jpg", "tiff", "pdf"] {
            assert_eq!(extract(b"sample", ext), (String::new(), "ocr_unavailable"));
        }
    }

    #[cfg(all(target_os = "macos", core_macos_ocr))]
    #[test]
    fn bad_scans_fail_and_tiny_icons_are_skipped() {
        use image::{DynamicImage, ImageFormat};
        let mut buffer = std::io::Cursor::new(Vec::new());
        DynamicImage::new_rgb8(32, 32)
            .write_to(&mut buffer, ImageFormat::Png)
            .unwrap();
        assert_eq!(extract(buffer.get_ref(), "png").1, "ocr_skipped");
        assert_eq!(extract(b"not a PDF", "pdf").1, "ocr_failed");
        assert_eq!(extract(b"not an image", "png").1, "ocr_failed");
    }
}
