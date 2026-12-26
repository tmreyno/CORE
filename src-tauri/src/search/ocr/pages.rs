//! Desktop page examination. The active window owns the index path and one
//! background job. The browser never supplies a database or output path.
use super::super::{get_search_index, indexer, SearchIndex};
use super::cache;
pub use super::cache::{PageDocument, PageText, PdfSource};
use crate::common::read_range_fully;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{atomic::Ordering, Arc, LazyLock, Mutex, Weak};

#[cfg(all(target_os = "macos", core_macos_ocr))]
use super::vision::Pdf;

#[cfg(not(all(target_os = "macos", core_macos_ocr)))]
struct Pdf {
    count: u32,
}
#[cfg(not(all(target_os = "macos", core_macos_ocr)))]
impl Pdf {
    fn open(_: Arc<dyn crate::common::EvidenceByteSource>, _: u64) -> Result<Self, String> {
        Err("Page OCR requires macOS Vision. Use the original PDF viewer on this device.".into())
    }
    fn page(&self, _: u32) -> Result<(String, &'static str), String> {
        Ok((String::new(), "ocr_unavailable"))
    }
}

use super::MAX_PDF_BYTES;
const MAX_RANGE: u32 = 250;

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    id: String,
    first: u32,
    last: u32,
    current: u32,
    processed: u32,
    skipped: u32,
    failed: u32,
    cancelled: bool,
    running: bool,
    error: Option<String>,
}

#[derive(Serialize)]
pub struct PageReport {
    cache: cache::PageStatus,
    job: Option<Progress>,
}

type Job = Arc<Mutex<Progress>>;
type Jobs = HashMap<String, (Weak<SearchIndex>, Job)>;
static JOBS: LazyLock<Mutex<Jobs>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn current_job(label: &str, index: &Arc<SearchIndex>) -> Option<Job> {
    let jobs = JOBS.lock().unwrap_or_else(|p| p.into_inner());
    let (owner, job) = jobs.get(label)?;
    Weak::ptr_eq(owner, &Arc::downgrade(index)).then(|| job.clone())
}

fn active_index(label: &str) -> Result<Arc<SearchIndex>, String> {
    get_search_index(label)
        .filter(|idx| !idx.closed.load(Ordering::Acquire))
        .ok_or_else(|| "Open a project with a search index to save page OCR.".to_string())
}

fn read_source(source: &PdfSource, cancelled: impl Fn() -> bool) -> Result<(Pdf, String), String> {
    if source.size == 0 || source.size > MAX_PDF_BYTES {
        return Err("Page recognition supports PDFs up to 1 GiB with a known size.".into());
    }
    let reader = indexer::examination_source(
        &source.container_path,
        &source.entry_path,
        source.data_addr,
        source.size,
    )?;
    if reader.len().map_err(|e| e.to_string())? != source.size {
        return Err("The PDF size changed. Check the evidence source and reopen the file.".into());
    }
    if source.size > 64 * 1024 * 1024
        && !matches!(reader.source_ref(),
        crate::common::EvidenceSourceRef::ContainerEntry {container_type: ref ty,..}
        | crate::common::EvidenceSourceRef::VfsEntry {container_type: Some(ref ty),..}
        if matches!(ty.as_str(), "e01"|"raw"|"ad1"))
    {
        return Err("Page recognition for this archive is limited to 64 MiB.".into());
    }
    let mut hash = Sha256::new();
    let mut offset = 0;
    while offset < source.size {
        if cancelled() {
            return Err("PDF read cancelled.".into());
        }
        let length = (source.size - offset).min(1024 * 1024) as usize;
        let bytes = read_range_fully(reader.as_ref(), offset, length)
            .map_err(|e| format!("Cannot verify PDF bytes at offset {offset}. {e}"))?;
        hash.update(&bytes);
        offset += length as u64;
    }
    let pdf = Pdf::open(reader, source.size).map_err(|e| match e.as_str() {
        "encrypted" => "Encrypted PDFs cannot be recognized.".to_owned(),
        "failed" => "Unable to read the PDF page list.".to_owned(),
        _ => e,
    })?;
    Ok((pdf, format!("{:x}", hash.finalize())))
}

fn validate_range(first: u32, last: u32, count: u32) -> Result<(), String> {
    if first == 0 || last < first || last > count {
        return Err(format!("Choose a page range between 1 and {count}."));
    }
    if last - first >= MAX_RANGE {
        return Err(format!("Choose at most {MAX_RANGE} pages per run."));
    }
    Ok(())
}

fn run(index: &SearchIndex, job: &Job, redo: bool) -> Result<(), String> {
    let snapshot = || job.lock().unwrap_or_else(|p| p.into_inner());
    let Progress {
        id, first, last, ..
    } = snapshot().clone();
    let db = cache::connect(&index.index_path, false)?;
    let (source, expected, count) = cache::lookup(&db, &id)?;
    validate_range(first, last, count)?;
    let (pdf, hash) = read_source(&source, || {
        index.closed.load(Ordering::Acquire) || snapshot().cancelled
    })?;
    if expected != hash {
        db.execute("DELETE FROM documents WHERE id=?", [&id])
            .map_err(|e| e.to_string())?;
        return Err("The source PDF changed. Reopen it before running recognition.".into());
    }
    if pdf.count != count {
        return Err("The page count changed. Reopen this PDF.".into());
    }
    for page in first..=last {
        if index.closed.load(Ordering::Acquire) || snapshot().cancelled {
            break;
        }
        snapshot().current = page;
        if !redo
            && cache::text(&db, &id, page)?
                .is_some_and(|row| matches!(row.status.as_str(), "ocr" | "ocr_empty"))
        {
            snapshot().skipped += 1;
        } else {
            let (text, status) = pdf.page(page)?;
            if index.closed.load(Ordering::Acquire) {
                break;
            }
            cache::store(&db, &id, page, status, &text)?;
            if !matches!(status, "ocr" | "ocr_empty") {
                snapshot().failed += 1;
            }
            if status == "ocr_unavailable" {
                return Err(
                    "Vision is still busy or unavailable. Retry the unfinished pages later.".into(),
                );
            }
        }
        snapshot().processed += 1;
    }
    Ok(())
}

async fn background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| format!("Page examination failed. {e}"))?
}

#[tauri::command]
pub async fn pdf_page_open(
    window: tauri::Window,
    source: PdfSource,
) -> Result<PageDocument, String> {
    let index = active_index(window.label())?;
    background(move || {
        let (pdf, hash) = read_source(&source, || index.closed.load(Ordering::Acquire))?;
        let count = pdf.count;
        if index.closed.load(Ordering::Acquire) {
            return Err("Project closed".into());
        }
        let mut db = cache::connect(&index.index_path, true)?;
        cache::register(&mut db, &source, &hash, count)
    })
    .await
}

#[tauri::command]
pub async fn pdf_page_recognize(
    window: tauri::Window,
    id: String,
    first: u32,
    last: u32,
    redo: bool,
) -> Result<(), String> {
    let label = window.label().to_owned();
    let index = active_index(&label)?;
    background(move || {
        let db = cache::connect(&index.index_path, false)?;
        let (_, _, count) = cache::lookup(&db, &id)?;
        validate_range(first, last, count)?;
        let job = Arc::new(Mutex::new(Progress {
            id,
            first,
            last,
            current: first,
            processed: 0,
            skipped: 0,
            failed: 0,
            running: true,
            cancelled: false,
            error: None,
        }));
        {
            let mut jobs = JOBS.lock().unwrap_or_else(|p| p.into_inner());
            jobs.retain(|_, (owner, _)| owner.strong_count() > 0);
            if let Some((owner, state)) = jobs.get(&label) {
                if Weak::ptr_eq(owner, &Arc::downgrade(&index))
                    && state.lock().unwrap_or_else(|p| p.into_inner()).running
                {
                    return Err("Page OCR is already running in this window.".into());
                }
            }
            jobs.insert(label, (Arc::downgrade(&index), job.clone()));
        }
        let worker = job.clone();
        let start = std::thread::Builder::new()
            .name("page-ocr".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(&index, &worker, redo)
                }))
                .unwrap_or_else(|_| {
                    Err("Page recognition stopped unexpectedly. Retry the remaining pages.".into())
                });
                let mut state = worker.lock().unwrap_or_else(|p| p.into_inner());
                state.error = result.err();
                state.running = false;
            });
        if let Err(error) = start {
            job.lock().unwrap_or_else(|p| p.into_inner()).running = false;
            return Err(format!("Cannot start page OCR. {error}"));
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn pdf_page_cancel(window: tauri::Window, id: String) -> Result<(), String> {
    let index = active_index(window.label())?;
    if let Some(job) = current_job(window.label(), &index) {
        let mut state = job.lock().unwrap_or_else(|p| p.into_inner());
        if state.id == id && state.running {
            state.cancelled = true;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn pdf_page_status(
    window: tauri::Window,
    id: String,
    query: String,
    offset: u32,
) -> Result<PageReport, String> {
    let index = active_index(window.label())?;
    let job = current_job(window.label(), &index);
    background(move || {
        // Capture job state before counting rows so the last poll always
        // includes the final commit after a job finishes.
        let job = job.map(|j| j.lock().unwrap_or_else(|p| p.into_inner()).clone());
        let conn = cache::connect(&index.index_path, false)?;
        let cache = cache::status(&conn, &id, &query, offset)?;
        Ok(PageReport { cache, job })
    })
    .await
}

#[tauri::command]
pub async fn pdf_page_text(
    window: tauri::Window,
    id: String,
    page: u32,
) -> Result<Option<PageText>, String> {
    let index = active_index(window.label())?;
    background(move || cache::text(&cache::connect(&index.index_path, false)?, &id, page)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_page_bounds_before_spawning() {
        assert!(validate_range(1, 250, 300).is_ok());
        for (start, end) in [(0, 1), (3, 2), (1, 251), (300, 301)] {
            assert!(validate_range(start, end, 300).is_err());
        }
    }
}
