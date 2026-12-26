// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! A JSON Lines result set contains one header and one row per matching
//! document. Publish only after exhausting the same snapshot and verifying
//! the staged file by reading it back.

use super::{coverage, query, SearchIndex};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReceipt {
    pub path: PathBuf,
    pub sha256: String,
    pub total_hits: u64,
}

#[derive(Serialize)]
struct Row<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    ordinal: u64,
    #[serde(flatten)]
    hit: &'a query::SearchHit,
}

fn io_error(error: io::Error) -> String {
    format!("Search export I/O error: {error}")
}

fn write_line(
    writer: &mut impl Write,
    digest: &mut Sha256,
    record: &impl Serialize,
) -> Result<(), String> {
    let mut data = serde_json::to_vec(record).map_err(|e| e.to_string())?;
    data.push(b'\n');
    writer.write_all(&data).map_err(io_error)?;
    digest.update(data);
    Ok(())
}

/// Always start at the first hit, including when the examiner is on a later
/// page. The caller can bind the export to the displayed search snapshot.
pub fn export_results(
    index: &SearchIndex,
    options: query::SearchOptions,
    destination: &Path,
    expected_snapshot: Option<&str>,
) -> Result<ExportReceipt, String> {
    export_tracked(index, options, destination, expected_snapshot, None)
}

pub(crate) fn export_tracked(
    index: &SearchIndex,
    mut options: query::SearchOptions,
    destination: &Path,
    expected_snapshot: Option<&str>,
    attempt: Option<&super::export_history::Attempt>,
) -> Result<ExportReceipt, String> {
    options.cursor = None;
    options.limit = 10_000;
    let result = export_pages(index, options, destination, expected_snapshot, attempt);
    if let (Some(attempt), Err(error)) = (attempt, &result) {
        attempt.fail(error).map_err(|e| format!("{error}. {e}"))?;
    }
    result
}

fn export_pages(
    index: &SearchIndex,
    mut options: query::SearchOptions,
    destination: &Path,
    expected_snapshot: Option<&str>,
    attempt: Option<&super::export_history::Attempt>,
) -> Result<ExportReceipt, String> {
    let parent = destination
        .parent()
        .filter(|_| destination.is_absolute() && destination.file_name().is_some())
        .ok_or("Select an absolute search export file path")?;
    if destination.try_exists().map_err(io_error)? {
        return Err("The export destination already exists. Choose a new file.".into());
    }
    query::validate_options(&options)?;
    let snapshot = query::snapshot(&index.searcher(), &options)?;
    if expected_snapshot.is_some_and(|displayed| displayed != snapshot) {
        return Err("Search index or filters changed. Refresh results before exporting.".into());
    }
    let check_open = || {
        if index.closed.load(Ordering::Acquire) {
            return Err("Search index closed during export".to_string());
        }
        if index
            .job
            .lock()
            .map_err(|e| e.to_string())?
            .upgrade()
            .is_some()
        {
            return Err("Wait for indexing to finish before exporting search results".into());
        }
        Ok(())
    };
    check_open()?;
    let summary = coverage::summary(index)?;
    let mut page = query::search(index, &options)?;
    let total_hits = page.total_hits;
    let header = serde_json::json!({
        "type": "header",
        "schemaVersion": 1,
        "createdUtc": chrono::Utc::now().to_rfc3339(),
        "options": query::normalized_search_options(&options),
        "totalHits": total_hits,
        "coverage": summary,
        "indexSnapshot": snapshot,
    });

    let stage = tempfile::Builder::new()
        .prefix(".core-search-")
        .suffix(".partial")
        .tempfile_in(parent)
        .map_err(io_error)?;
    if let Some(attempt) = attempt {
        attempt.start(destination, stage.path(), &header)?;
    }
    let mut digest = Sha256::new();
    {
        let mut writer = BufWriter::with_capacity(128 * 1024, stage.as_file());
        write_line(&mut writer, &mut digest, &header)?;
        #[cfg(test)]
        if std::env::var("CORE_TEST_SEARCH_EXIT").as_deref() == Ok("header") {
            writer.flush().map_err(io_error)?;
            crash_at("header");
        }
        // Keep only fixed-size fingerprints across pages. Never let a repeated
        // document compensate for a missing result in an otherwise valid count.
        let mut seen = HashSet::<[u8; 32]>::new();
        let mut ordinal = 0;
        loop {
            check_open()?;
            if page.snapshot != snapshot || page.total_hits != total_hits {
                return Err("Search changed during export. Refresh results and retry.".into());
            }
            if page.hits.is_empty() && page.next_cursor.is_some() {
                return Err("Empty intermediate search page".into());
            }
            for hit in &page.hits {
                if hit.doc_id.is_empty() || !seen.insert(Sha256::digest(&hit.doc_id).into()) {
                    return Err("Missing or repeated document identity in search results".into());
                }
                ordinal += 1;
                write_line(
                    &mut writer,
                    &mut digest,
                    &Row {
                        kind: "hit",
                        ordinal,
                        hit,
                    },
                )?;
            }
            options.cursor = page.next_cursor;
            if options.cursor.is_none() {
                break;
            }
            if ordinal >= total_hits {
                return Err("Unexpected continuation beyond reported search total".into());
            }
            page = query::search(index, &options)?;
        }
        if ordinal != total_hits {
            return Err(format!(
                "Expected {total_hits} search hits, received {ordinal}"
            ));
        }
        writer.flush().map_err(io_error)?;
    }

    stage.as_file().sync_all().map_err(io_error)?;
    let expected = digest.finalize();
    let mut actual = Sha256::new();
    io::copy(&mut stage.reopen().map_err(io_error)?, &mut actual).map_err(io_error)?;
    if actual.finalize() != expected {
        return Err("Search export failed SHA-256 read-back verification".into());
    }
    check_open()?;
    if query::snapshot(&index.searcher(), &options)? != snapshot {
        return Err("Search index changed before export completed. Refresh and retry.".into());
    }
    let receipt = ExportReceipt {
        path: destination.to_owned(),
        sha256: hex::encode(expected),
        total_hits,
    };
    let bytes = stage.as_file().metadata().map_err(io_error)?.len();
    let publish = || {
        #[cfg(test)]
        crash_at("prepared");
        stage
            .persist_noclobber(destination)
            .map_err(|e| io_error(e.error))?;
        #[cfg(test)]
        crash_at("published");
        Ok(())
    };
    if let Some(attempt) = attempt {
        attempt.publish(&receipt, bytes, publish)?;
    } else {
        publish()?;
    }
    #[cfg(test)]
    crash_at("committed");
    Ok(receipt)
}

#[cfg(test)]
fn crash_at(point: &str) {
    if std::env::var("CORE_TEST_SEARCH_EXIT").as_deref() == Ok(point) {
        std::process::exit(78);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture() -> (tempfile::TempDir, SearchIndex, query::SearchOptions) {
        let root = tempfile::tempdir().unwrap();
        let index = SearchIndex::open_or_create(&root.path().join("idx")).unwrap();
        for i in 0..9 {
            let path = format!("folder/report\n{i}.txt");
            index
                .add_document(
                    &format!("disk:{path}"),
                    "disk",
                    "e01",
                    &path,
                    "report.txt",
                    "txt",
                    "word",
                    i,
                    0,
                    false,
                    "document",
                )
                .unwrap();
        }
        index.commit().unwrap();
        let options = serde_json::from_value(serde_json::json!({
            "query":"report", "minSize":2, "limit":2
        }))
        .unwrap();
        (root, index, options)
    }

    #[test]
    fn exports_every_page_once_and_escapes_newlines() {
        let (root, index, options) = fixture();
        let path = root.path().join("result.jsonl");
        let receipt = export_pages(&index, options, &path, None, None).unwrap();
        let data = fs::read_to_string(&path).unwrap();
        assert_eq!(receipt.sha256, hex::encode(Sha256::digest(&data)));
        assert_eq!(receipt.total_hits, 7);
        let lines: Vec<serde_json::Value> = data
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(lines.len(), 8);
        assert_eq!(lines[0]["type"], "header");
        assert_eq!(lines[0]["totalHits"], 7);
        assert_eq!(lines[0]["options"]["minSize"], 2);
        assert!(lines[0]["coverage"].is_object());
        let mut sizes = Vec::new();
        for (i, hit) in lines.iter().enumerate().skip(1) {
            assert_eq!(hit["type"], "hit");
            assert_eq!(hit["ordinal"], i);
            let size = hit["size"].as_u64().unwrap();
            assert_eq!(hit["entryPath"], format!("folder/report\n{size}.txt"));
            sizes.push(size);
        }
        sizes.sort_unstable();
        assert_eq!(sizes, (2..9).collect::<Vec<_>>());
    }

    #[test]
    fn exports_from_first_hit_and_rejects_stale_or_occupied_destinations() {
        let (root, index, mut options) = fixture();
        let first = query::search(&index, &options).unwrap();
        options.cursor = first.next_cursor;
        assert!(options.cursor.is_some());
        let path = root.path().join("result.jsonl");
        let displayed = Some(first.snapshot.as_str());
        let receipt = export_results(&index, options.clone(), &path, displayed).unwrap();
        assert_eq!(receipt.total_hits, 7);
        let before = fs::read(&path).unwrap();
        assert!(export_results(&index, options.clone(), &path, displayed).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        index.delete_container("disk").unwrap();
        index.commit().unwrap();
        let second = root.path().join("empty.jsonl");
        assert!(export_results(&index, options.clone(), &second, displayed).is_err());
        assert!(!second.exists());
        assert_eq!(
            export_results(&index, options, &second, None)
                .unwrap()
                .total_hits,
            0
        );
        assert_eq!(fs::read_to_string(second).unwrap().lines().count(), 1);
    }

    #[test]
    fn invalid_result_cleans_up_staging_and_never_publishes() {
        let (root, index, options) = fixture();
        index
            .add_document(
                "",
                "disk",
                "e01",
                "report.txt",
                "report.txt",
                "txt",
                "",
                42,
                0,
                false,
                "document",
            )
            .unwrap();
        index.commit().unwrap();
        let path = root.path().join("invalid.jsonl");
        let error = export_results(&index, options, &path, None).unwrap_err();
        assert!(error.contains("document identity"));
        assert!(!path.exists());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}
