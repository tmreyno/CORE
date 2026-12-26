//! Per-entry text coverage is committed in the same document as the indexed text.
use super::SearchIndex;
use serde_json::{json, Value};
use tantivy::{collector::Count, query::TermQuery, schema::IndexRecordOption, Term};

pub(super) const STATES: &[&str] = &[
    "directory",
    "empty",
    "metadata_only",
    "extracted",
    "partial",
    "forensic",
    "mail",
    "legacy",
    "ocr",
    "ocr_skipped",
    "ocr_empty",
    "ocr_failed",
    "ocr_unavailable",
    "unsupported",
    "encrypted",
    "failed",
    "unreadable",
    "oversized",
    "empty_text",
    "unknown",
];

pub fn summary(index: &SearchIndex) -> Result<Value, String> {
    let reader = index.searcher();
    let mut counts = serde_json::Map::new();
    let mut accounted = 0;
    let mut limited = 0;
    for &status in STATES {
        let term = Term::from_field_text(index.fields.coverage, status);
        let count = reader
            .search(&TermQuery::new(term, IndexRecordOption::Basic), &Count)
            .map_err(|e| e.to_string())? as u64;
        accounted += count;
        if !matches!(status, "directory" | "empty" | "extracted") {
            limited += count;
        }
        counts.insert(status.into(), count.into());
    }
    if accounted != reader.num_docs() {
        return Err("Unaccounted search entries. Rebuild the index.".into());
    }
    let meta = index.index.load_metas().map_err(|e| e.to_string())?;
    let mode = super::inventory::recorded_content(meta.payload.as_deref());
    // The same status is exported with search hits. A completed catalog
    // makes no claim about the readability of individual bodies.
    let status = if accounted == 0 {
        "empty"
    } else if mode == Some(false) && counts["metadata_only"] == limited && limited != 0 {
        "metadata_only"
    } else if limited != 0 {
        "partial"
    } else if mode.is_none() {
        "unconfirmed"
    } else {
        "indexed"
    };
    Ok(json!({
        "scope":"entireIndex",
        "total":accounted, "counts":counts, "limited":limited,
        "inventoryRecorded":mode.is_some(), "status":status,
        "sourceLimitBytes":super::indexer::MAX_CONTENT_SOURCE_BYTES,
        "streamTextLimitBytes":super::indexer::MAX_STREAM_TEXT_BYTES,
        "textLimitBytes":super::indexer::MAX_CONTENT_SIZE
    }))
}

/// Use the same content flags and live documents as the index-wide totals.
/// A partial extraction can produce no text, while punctuation alone can
/// be searchable even when Tantivy did not emit a token.
pub(super) fn add_source_counts(
    output: &mut std::collections::BTreeMap<String, SourceCoverage>,
    fields: &super::SearchFields,
    segment: &tantivy::SegmentReader,
    has_content: &[bool],
) -> tantivy::Result<()> {
    use tantivy::{DocSet, TERMINATED};
    let states = segment.inverted_index(fields.coverage)?;
    let mut rows = vec!["unknown"; segment.max_doc() as usize];
    for &status in STATES {
        let term = Term::from_field_text(fields.coverage, status);
        if let Some(mut p) = states.read_postings(&term, IndexRecordOption::Basic)? {
            while p.doc() != TERMINATED {
                rows[p.doc() as usize] = status;
                p.advance();
            }
        }
    }
    let sources = segment.inverted_index(fields.container_path)?;
    let mut terms = sources.terms().stream()?;
    while terms.advance() {
        let mut docs =
            sources.read_postings_from_terminfo(terms.value(), IndexRecordOption::Basic)?;
        let name = String::from_utf8_lossy(terms.key()).into_owned();
        let row = output.entry(name).or_default();
        while docs.doc() != TERMINATED {
            let doc = docs.doc();
            if !segment.is_deleted(doc) {
                let status = rows[doc as usize];
                *row.counts.entry(status).or_default() += 1;
                if status != "directory" {
                    row.files += 1;
                    row.searchable += u64::from(has_content[doc as usize]);
                }
            }
            docs.advance();
        }
    }
    Ok(())
}
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct SourceCoverage {
    pub files: u64,
    pub searchable: u64,
    pub counts: std::collections::BTreeMap<&'static str, u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_legacy_index_is_preserved_without_reusing_its_mixed_content() {
        let root = tempfile::tempdir().unwrap();
        let mut old = tantivy::schema::Schema::builder();
        old.add_text_field("content", tantivy::schema::TEXT | tantivy::schema::STORED);
        let schema = old.build();
        drop(tantivy::Index::create_in_dir(root.path(), schema.clone()).unwrap());
        let before = std::fs::read(root.path().join("meta.json")).unwrap();
        let ix = SearchIndex::open_or_create(root.path()).unwrap();
        assert_eq!(summary(&ix).unwrap()["status"], "empty");
        assert_eq!(
            std::fs::read(root.path().join("meta.json")).unwrap(),
            before
        );
        assert_eq!(
            tantivy::Index::open_in_dir(root.path()).unwrap().schema(),
            schema
        );
        assert!(ix.index_path.ends_with("coverage-v1"));
    }

    #[test]
    fn completed_metadata_inventory_is_distinct_from_an_incomplete_crawl() {
        let tmp = tempfile::tempdir().unwrap();
        let index = SearchIndex::open_or_create(tmp.path()).unwrap();
        index
            .add_with_coverage(
                "id",
                "image",
                "e01",
                "n",
                "n",
                "txt",
                "",
                4,
                0,
                false,
                "text",
                "metadata_only",
                "",
            )
            .unwrap();
        index.commit().unwrap();
        assert_eq!(summary(&index).unwrap()["inventoryRecorded"], false);
        index
            .commit_with_inventory(Some(
                &serde_json::json!([
                    crate::search::inventory::INVENTORY_VERSION,
                    false,
                    [["image.E01", 245, 1]]
                ])
                .to_string(),
            ))
            .unwrap();
        let report = summary(&index).unwrap();
        assert_eq!(report["status"], "metadata_only");
        assert_eq!(report["limited"], 1);
    }

    #[test]
    fn counts_only_live_entries_including_unsearched_files() {
        let tmp = tempfile::tempdir().unwrap();
        let index = SearchIndex::open_or_create(tmp.path()).unwrap();
        for (id, status) in [("a", "extracted"), ("a", "partial"), ("b", "metadata_only")] {
            index
                .add_with_coverage(
                    id, "image", "e01", id, id, "txt", "", 15, 0, false, "text", status, "",
                )
                .unwrap();
        }
        index.commit().unwrap();
        let coverage = summary(&index).unwrap();
        assert_eq!(coverage["total"], 2);
        let stats = index.stats().unwrap();
        let row = &stats.by_source["image"];
        assert_eq!(row.files, 2);
        assert_eq!(row.searchable, 0);
        assert_eq!(row.counts["metadata_only"], 1);
        assert!(!row.counts.contains_key("extracted"));
        assert_eq!(coverage["limited"], 2);
        assert_eq!(coverage["counts"]["extracted"], 0);
        assert_eq!(coverage["counts"]["metadata_only"], 1);
        assert_eq!(coverage["status"], "partial");
        assert_eq!(coverage["inventoryRecorded"], false);
    }

    #[test]
    fn source_counts_require_text_even_for_partial_extractions() {
        let tmp = tempfile::tempdir().unwrap();
        let index = SearchIndex::open_or_create(tmp.path()).unwrap();
        for (id, text) in [("empty", ""), ("tokens", "excerpt"), ("literal", "!!!")] {
            index
                .add_with_coverage(
                    id, "disk.E01", "e01", id, id, "txt", text, 12, 0, false, "text", "partial",
                    "metadata",
                )
                .unwrap();
        }
        index.commit().unwrap();
        let stats = index.stats().unwrap();
        let source = &stats.by_source["disk.E01"];
        assert_eq!(source.files, 3);
        assert_eq!(source.counts["partial"], 3);
        assert_eq!(source.searchable, 2);
        assert_eq!(source.searchable, stats.content_indexed_docs);
    }

    #[test]
    fn coverage_groups_find_the_counted_entries_across_images() {
        use super::super::query;
        let tmp = tempfile::tempdir().unwrap();
        let index = SearchIndex::open_or_create(tmp.path()).unwrap();
        for (path, kind) in [("disk.E01", "e01"), ("logical.ad1", "ad1")] {
            for &status in STATES {
                index
                    .add_with_coverage(
                        &format!("{path}/{status}"),
                        path,
                        kind,
                        status,
                        status,
                        "",
                        "",
                        0,
                        0,
                        status == "directory",
                        "",
                        status,
                        "",
                    )
                    .unwrap();
            }
        }
        index.commit_with_inventory(Some("unrecognized")).unwrap();
        let coverage = summary(&index).unwrap();
        let stats = index.stats().unwrap();
        assert_eq!(stats.by_source.len(), 2);
        for row in stats.by_source.values() {
            assert_eq!(row.files, STATES.len() as u64 - 1);
            assert_eq!(row.counts["unreadable"], 1);
        }
        assert_eq!(coverage["inventoryRecorded"], false);
        for &status in STATES {
            let options = serde_json::from_value(json!({
                "query": format!("coverage:{status}"),
                "includeDirs": status == "directory"
            }))
            .unwrap();
            let hits = query::search(&index, &options).unwrap();
            assert_eq!(hits.total_hits, 2, "{status}");
            assert_eq!(coverage["counts"][status], hits.total_hits);
            assert!(hits.hits.iter().all(|hit| hit.coverage == status));
        }
    }
}
