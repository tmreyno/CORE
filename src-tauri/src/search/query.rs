// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

//! Search query engine for the Tantivy search index.
//!
//! Parses user queries, applies filters, executes search, and generates
//! result snippets with highlighted matches.

use regex::{Regex, RegexBuilder};
use std::ops::Bound;
use std::sync::Arc;

use sha2::{Digest, Sha256};
use std::cmp::Reverse;
use tantivy::collector::{Count, TopDocs};
use tantivy::index::SegmentId;
use tantivy::query::{AllQuery, BooleanQuery, Occur, Query, QueryParser, RangeQuery, TermQuery};
use tantivy::schema::{IndexRecordOption, Value};
use tantivy::snippet::SnippetGenerator;
use tantivy::{DocAddress, DocSet, Searcher, TantivyDocument, Term, TERMINATED};
use tracing::debug;

use super::SearchIndex;

const DEFAULT_SEARCH_LIMIT: usize = 100;
const MAX_SEARCH_RESULTS: usize = 10_000;
const MAX_SEARCH_QUERY_CHARS: usize = 2048;
const MAX_SEARCH_FILTER_VALUES: usize = 256;
const MAX_SEARCH_FILTER_VALUE_CHARS: usize = 512;
const MAX_SEARCH_SNIPPET_CHARS: usize = 4096;
const SEARCH_TRUNCATED_SUFFIX: &str = "... [truncated]";

// =============================================================================
// Search Result Types
// =============================================================================

/// A search result from the Tantivy index.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    /// Unique document ID
    pub doc_id: String,
    /// Container file path
    pub container_path: String,
    /// Container type (e.g., "ad1", "e01", "zip")
    pub container_type: String,
    /// Full path within the container
    pub entry_path: String,
    /// Filename
    pub filename: String,
    /// File extension
    pub extension: String,
    /// File size in bytes
    pub size: u64,
    /// Last modified timestamp (unix)
    pub modified: i64,
    /// Is this a directory?
    pub is_dir: bool,
    /// File category
    pub file_category: String,
    pub coverage: String,
    /// BM25 relevance score
    pub score: f32,
    /// Snippet with `<mark>` highlighted matches (from content or filename)
    pub snippet: String,
    /// Whether this was a content match (vs metadata/filename match)
    pub content_match: bool,
    pub artifact_match: bool,
}

/// Standard uses the index grammar. All other modes match stored fields
/// directly, including punctuation and tokens too long for the tokenizer.
#[derive(Debug, Default, Copy, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchMode {
    #[default]
    Standard,
    WholeWord,
    Substring,
    Phrase,
    Wildcard,
    Regex,
}

/// Search options.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchOptions {
    /// The user's search query string
    pub query: String,
    #[serde(default)]
    pub match_mode: MatchMode,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub content_only: bool,
    /// Maximum results to return
    #[serde(default = "default_limit")]
    pub limit: usize,
    /// Resume a page on the same query and index snapshot.
    #[serde(default, skip_serializing)]
    pub cursor: Option<String>,
    /// Filter by container type(s): ["ad1", "e01", "zip", ...]
    #[serde(default)]
    pub container_types: Vec<String>,
    /// Filter by file extension(s): ["pdf", "docx", "txt", ...]
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Filter by file category(s): ["document", "email", "code", ...]
    #[serde(default)]
    pub categories: Vec<String>,
    /// Minimum file size (bytes)
    pub min_size: Option<u64>,
    /// Maximum file size (bytes)
    pub max_size: Option<u64>,
    /// Include directories in results
    #[serde(default)]
    pub include_dirs: bool,
    /// Search file content (in addition to filename/path)
    #[serde(default = "default_true")]
    pub search_content: bool,
    /// Filter by specific container path
    pub container_path: Option<String>,
}

fn default_limit() -> usize {
    DEFAULT_SEARCH_LIMIT
}

fn default_true() -> bool {
    true
}

fn normalized_search_limit(limit: usize) -> usize {
    limit.clamp(1, MAX_SEARCH_RESULTS)
}

pub(super) fn validate_options(options: &SearchOptions) -> Result<(), String> {
    if options.query.chars().count() > MAX_SEARCH_QUERY_CHARS {
        return Err("Search expression exceeds the 2048-character limit".into());
    }
    if options.match_mode == MatchMode::Standard {
        if options.content_only || options.case_sensitive {
            return Err(
                "Select a stored text mode for content-only or case-sensitive search".into(),
            );
        }
    } else if options.query.is_empty()
        || (options.match_mode == MatchMode::Phrase && options.query.trim().is_empty())
    {
        return Err("A search expression is required".into());
    }
    if options.content_only && !options.search_content {
        return Err("Content-only search requires content search".into());
    }
    for values in [
        &options.extensions,
        &options.categories,
        &options.container_types,
    ] {
        if values.len() > MAX_SEARCH_FILTER_VALUES
            || values
                .iter()
                .any(|v| v.chars().count() > MAX_SEARCH_FILTER_VALUE_CHARS)
        {
            return Err("Too many search filters or a filter value is too long".into());
        }
    }
    if options
        .container_path
        .as_ref()
        .is_some_and(|s| s.chars().count() > MAX_SEARCH_FILTER_VALUE_CHARS)
    {
        return Err("The container path exceeds the search filter limit".into());
    }
    Ok(())
}

pub(super) fn normalized_search_options(options: &SearchOptions) -> SearchOptions {
    SearchOptions {
        query: if options.match_mode == MatchMode::Standard {
            truncate_input_chars(options.query.trim(), MAX_SEARCH_QUERY_CHARS)
        } else {
            options.query.clone()
        },
        match_mode: options.match_mode,
        case_sensitive: options.case_sensitive,
        content_only: options.content_only,
        limit: normalized_search_limit(options.limit),
        cursor: options.cursor.clone(),
        container_types: normalized_filter_values(&options.container_types),
        extensions: normalized_filter_values(&options.extensions),
        categories: normalized_filter_values(&options.categories),
        min_size: options.min_size,
        max_size: options.max_size,
        include_dirs: options.include_dirs,
        search_content: options.search_content,
        container_path: options
            .container_path
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| truncate_input_chars(value, MAX_SEARCH_FILTER_VALUE_CHARS)),
    }
}

fn normalized_filter_values(values: &[String]) -> Vec<String> {
    let mut normalized = Vec::new();
    for value in values.iter().take(MAX_SEARCH_FILTER_VALUES) {
        let value =
            truncate_input_chars(value.trim(), MAX_SEARCH_FILTER_VALUE_CHARS).to_lowercase();
        if !value.is_empty() && !normalized.iter().any(|existing| existing == &value) {
            normalized.push(value);
        }
    }
    normalized
}

fn truncate_input_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    let end = value
        .char_indices()
        .nth(max_chars)
        .map(|(idx, _)| idx)
        .unwrap_or(value.len());
    value[..end].to_string()
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }

    let suffix_chars = SEARCH_TRUNCATED_SUFFIX.chars().count();
    let keep_chars = max_chars.saturating_sub(suffix_chars);
    let end = value
        .char_indices()
        .nth(keep_chars)
        .map(|(idx, _)| idx)
        .unwrap_or(value.len());
    let mut truncated = String::with_capacity(end + SEARCH_TRUNCATED_SUFFIX.len());
    truncated.push_str(&value[..end]);
    truncated.push_str(SEARCH_TRUNCATED_SUFFIX);
    truncated
}

fn bounded_snippet_html(value: String) -> String {
    truncate_chars(&value, MAX_SEARCH_SNIPPET_CHARS)
}

/// Search results with aggregate info.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    /// Matching results (up to options.limit)
    pub hits: Vec<SearchHit>,
    /// Total number of matching documents (before limit)
    pub total_hits: u64,
    pub next_cursor: Option<String>,
    pub snapshot: String,
    /// How long the search took (ms)
    pub elapsed_ms: u64,
    /// Current page facet counts by category
    pub category_counts: Vec<FacetCount>,
    /// Current page facet counts by container type
    pub container_type_counts: Vec<FacetCount>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FacetCount {
    pub label: String,
    pub count: u64,
}

// =============================================================================
// Query Execution
// =============================================================================

/// Page size may change between the preview and an export of the same search.
pub(super) fn snapshot(searcher: &Searcher, options: &SearchOptions) -> Result<String, String> {
    let mut options = normalized_search_options(options);
    options.limit = DEFAULT_SEARCH_LIMIT;
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&options).map_err(|e| e.to_string())?);
    for segment in searcher.segment_readers() {
        hash.update(segment.segment_id().uuid_string());
        hash.update(segment.delete_opstamp().unwrap_or_default().to_le_bytes());
    }
    Ok(format!("{:x}", hash.finalize()))
}

type Rank = (f32, Reverse<(SegmentId, u32)>);
type RankedDoc = ((bool, Rank), DocAddress);

fn indexed_page(
    searcher: &Searcher,
    query: &dyn Query,
    boundary: Option<Rank>,
    result_limit: usize,
) -> Result<(usize, Vec<RankedDoc>), String> {
    // Count every filtered match. Rank entries after the boundary ahead of
    // earlier pages, keeping at most one page plus a lookahead per segment.
    let page = TopDocs::with_limit(result_limit + 1).tweak_score(
        move |reader: &tantivy::SegmentReader| {
            let segment = reader.segment_id();
            move |doc: u32, score: f32| {
                let rank = (score, Reverse((segment, doc)));
                (boundary.is_none_or(|last| rank < last), rank)
            }
        },
    );
    let (total, mut top_docs) = searcher
        .search(query, &(Count, page))
        .map_err(|e| format!("Search failed: {}", e))?;
    top_docs.retain(|((eligible, _), _)| *eligible);
    Ok((total, top_docs))
}

fn stored_matcher(options: &SearchOptions) -> Result<Option<Regex>, String> {
    let q = &options.query;
    let source = match options.match_mode {
        MatchMode::Standard => return Ok(None),
        MatchMode::WholeWord => format!(r"\b{{start-half}}{}\b{{end-half}}", regex::escape(q)),
        MatchMode::Substring => regex::escape(q),
        MatchMode::Phrase => {
            let words = q.split_whitespace().map(regex::escape).collect::<Vec<_>>();
            format!(r"\b{{start-half}}{}\b{{end-half}}", words.join(r"\s+"))
        }
        MatchMode::Wildcard => regex::escape(q).replace(r"\*", ".*").replace(r"\?", "."),
        MatchMode::Regex => q.clone(),
    };
    RegexBuilder::new(&source)
        .case_insensitive(!options.case_sensitive)
        .dot_matches_new_line(options.match_mode == MatchMode::Wildcard)
        .size_limit(4 * 1024 * 1024)
        .build()
        .map(Some)
        .map_err(|e| format!("Invalid or oversized search expression. {e}"))
}

fn stored_match<'a>(
    doc: &'a TantivyDocument,
    fields: &super::SearchFields,
    options: &SearchOptions,
    pattern: &Regex,
) -> Option<(&'a str, regex::Match<'a>, bool)> {
    for (field, content) in [
        (fields.content, true),
        (fields.filename, false),
        (fields.entry_path, false),
    ] {
        if (content && !options.search_content) || (!content && options.content_only) {
            continue;
        }
        let Some(text) = doc
            .get_first(field)
            .and_then(|v| v.as_str())
            .filter(|t| !t.is_empty())
        else {
            continue;
        };
        if let Some(matched) = pattern.find(text) {
            return Some((text, matched, content));
        }
    }
    None
}

fn escape(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn highlight_literal(text: &str, matched: regex::Match<'_>) -> String {
    let before = &text[..matched.start()];
    let from = before.char_indices().rev().nth(79).map_or(0, |(n, _)| n);
    let context = text[matched.end()..].chars().take(80).collect::<String>();
    let keyword = truncate_chars(matched.as_str(), 512);
    format!(
        "{}<b>{}</b>{}",
        escape(&before[from..]),
        escape(&keyword),
        escape(&context)
    )
}

/// One bit per document, scoped to one index and one normalized query.
/// Subsequent pages do not need to decompress all searchable text again.
pub(super) struct LiteralMatches {
    snapshot: String,
    segments: Vec<Vec<u64>>,
    total: usize,
}

impl LiteralMatches {
    fn page(&self, searcher: &Searcher, boundary: Option<Rank>, limit: usize) -> Vec<RankedDoc> {
        let mut docs = Vec::with_capacity(limit);
        let mut order = searcher
            .segment_readers()
            .iter()
            .enumerate()
            .collect::<Vec<_>>();
        order.sort_unstable_by_key(|(_, reader)| reader.segment_id());
        for (ord, reader) in order {
            let segment = reader.segment_id();
            for (word, &bits) in self.segments[ord].iter().enumerate() {
                let mut rest = bits;
                while rest != 0 {
                    let doc = word as u32 * 64 + rest.trailing_zeros();
                    rest &= rest - 1;
                    let rank = (1.0, Reverse((segment, doc)));
                    if boundary.is_none_or(|last| rank < last) {
                        docs.push(((true, rank), DocAddress::new(ord as u32, doc)));
                        if docs.len() == limit {
                            return docs;
                        }
                    }
                }
            }
        }
        docs
    }
}

fn literal_matches(
    index: &SearchIndex,
    searcher: &Searcher,
    options: &SearchOptions,
    snapshot: &str,
    filters: &dyn Query,
    pattern: &Regex,
) -> Result<Arc<LiteralMatches>, String> {
    let cache = || {
        index
            .literal_matches
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    };
    if let Some(previous) = cache().as_ref().filter(|hits| hits.snapshot == snapshot) {
        return Ok(previous.clone());
    }
    let weight = filters
        .weight(tantivy::query::EnableScoring::disabled_from_searcher(
            searcher,
        ))
        .map_err(|e| e.to_string())?;
    let mut hits = LiteralMatches {
        snapshot: snapshot.to_owned(),
        segments: Vec::new(),
        total: 0,
    };
    for (ord, segment) in searcher.segment_readers().iter().enumerate() {
        let mut mask = vec![0u64; (segment.max_doc() as usize).div_ceil(64)];
        let mut scorer = weight.scorer(segment, 1.0).map_err(|e| e.to_string())?;
        while scorer.doc() != TERMINATED {
            let id = scorer.doc();
            if !segment.is_deleted(id) {
                let doc = searcher
                    .doc::<TantivyDocument>(DocAddress::new(ord as u32, id))
                    .map_err(|e| format!("Cannot read stored search document. {e}"))?;
                if stored_match(&doc, &index.fields, options, pattern).is_some() {
                    mask[(id / 64) as usize] |= 1u64 << (id % 64);
                    hits.total += 1;
                }
            }
            scorer.advance();
        }
        hits.segments.push(mask);
    }
    let hits = Arc::new(hits);
    *cache() = Some(hits.clone());
    Ok(hits)
}

/// Execute a search against the index.
pub fn search(index: &SearchIndex, options: &SearchOptions) -> Result<SearchResults, String> {
    let start = std::time::Instant::now();
    let searcher = index.searcher();
    let fields = &index.fields;
    validate_options(options)?;
    let options = normalized_search_options(options);
    let result_limit = options.limit;

    // Build the query
    let query = build_query(index, &options)?;

    // Bind continuation to the normalized request and immutable segment versions.
    // Keep exact score bits so ties cannot move across a page boundary.
    let snapshot = snapshot(&searcher, &options)?;
    let boundary = if let Some(cursor) = &options.cursor {
        let (stamp, bits, segment, doc): (String, u32, SegmentId, u32) =
            serde_json::from_str(cursor).map_err(|_| "Invalid search cursor")?;
        if stamp != snapshot || !f32::from_bits(bits).is_finite() {
            return Err("Search index or filters changed. Restart the search.".into());
        }
        Some((f32::from_bits(bits), Reverse((segment, doc))))
    } else {
        None
    };

    let matcher = stored_matcher(&options)?;
    let (total, mut top_docs) = if let Some(pattern) = &matcher {
        let hits = literal_matches(index, &searcher, &options, &snapshot, &*query, pattern)?;
        (hits.total, hits.page(&searcher, boundary, result_limit + 1))
    } else {
        indexed_page(&searcher, &*query, boundary, result_limit)?
    };
    let next_cursor = if top_docs.len() > result_limit {
        top_docs.truncate(result_limit);
        let ((_, (score, Reverse((segment, doc)))), _) = top_docs[result_limit - 1];
        Some(
            serde_json::to_string(&(&snapshot, score.to_bits(), segment, doc))
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };

    // Build snippet generators for filename and content
    let filename_snippet_gen = SnippetGenerator::create(&searcher, &query, fields.filename)
        .map_err(|e| format!("Snippet gen (filename): {}", e))?;

    let content_snippet_gen = if options.search_content {
        SnippetGenerator::create(&searcher, &query, fields.content).ok()
    } else {
        None
    };

    let artifact_snippet_gen = if options.search_content && matcher.is_none() {
        SnippetGenerator::create(&searcher, &query, fields.artifact).ok()
    } else {
        None
    };

    // Collect results
    let mut hits = Vec::with_capacity(result_limit);
    for ((_, (score, _)), doc_addr) in top_docs {
        let doc = searcher
            .doc::<TantivyDocument>(doc_addr)
            .map_err(|e| format!("Failed to retrieve doc: {}", e))?;

        let is_dir_val = doc
            .get_first(fields.is_dir)
            .and_then(|v| v.as_u64())
            .unwrap_or(0);

        // Filter out directories if not requested
        if is_dir_val == 1 && !options.include_dirs {
            continue;
        }

        let doc_id = get_text(&doc, fields.doc_id);
        let container_path = get_text(&doc, fields.container_path);
        let container_type = get_text(&doc, fields.container_type);
        let entry_path = get_text(&doc, fields.entry_path);
        let filename = get_text(&doc, fields.filename);
        let extension = get_text(&doc, fields.extension);
        let file_category = get_text(&doc, fields.file_category);
        let size = doc
            .get_first(fields.size)
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let modified = doc
            .get_first(fields.modified)
            .and_then(|v| v.as_i64())
            .unwrap_or(0);

        let snippet_for = |gen: &SnippetGenerator| {
            let html = bounded_snippet_html(gen.snippet_from_doc(&doc).to_html());
            html.contains("<b>").then_some(html)
        };
        let coverage = get_text(&doc, fields.coverage);
        let (snippet, content_match, artifact_match) = if let Some(pattern) = &matcher {
            let (source, matched, content) = stored_match(&doc, fields, &options, pattern)
                .ok_or("A cached search hit no longer matches the stored document")?;
            (highlight_literal(source, matched), content, false)
        } else if let Some(text) = content_snippet_gen.as_ref().and_then(snippet_for) {
            (text, true, false)
        } else if let Some(text) = artifact_snippet_gen.as_ref().and_then(snippet_for) {
            (text, false, true)
        } else if options.search_content
            && options.query.strip_prefix("coverage:") == Some(coverage.as_str())
            && matches!(coverage.as_str(), "ocr" | "legacy" | "mail" | "forensic")
        {
            // Browsing a coverage group selects a file, not a keyword. Keep
            // both match flags false so exports retain this distinction.
            let body = doc
                .get_first(fields.content)
                .and_then(|v| v.as_str())
                .unwrap_or("");
            (escape(&truncate_chars(body, 512)), false, false)
        } else {
            (
                snippet_for(&filename_snippet_gen).unwrap_or_default(),
                false,
                false,
            )
        };

        hits.push(SearchHit {
            doc_id,
            container_path,
            container_type,
            entry_path,
            filename,
            extension,
            size,
            modified,
            is_dir: is_dir_val == 1,
            file_category,
            coverage,
            score,
            snippet,
            content_match,
            artifact_match,
        });
    }

    // Build facet counts (cheap — counts from results, not from all docs)
    let category_counts = count_facets(&hits, |h| &h.file_category);
    let container_type_counts = count_facets(&hits, |h| &h.container_type);

    let elapsed_ms = start.elapsed().as_millis() as u64;
    debug!(
        "Search '{}' returned {} hits in {}ms",
        options.query,
        hits.len(),
        elapsed_ms
    );

    Ok(SearchResults {
        hits,
        total_hits: total as u64,
        next_cursor,
        snapshot,
        elapsed_ms,
        category_counts,
        container_type_counts,
    })
}

// =============================================================================
// Query Building
// =============================================================================

fn build_query(index: &SearchIndex, options: &SearchOptions) -> Result<Box<dyn Query>, String> {
    let fields = &index.fields;
    let mut subqueries: Vec<(Occur, Box<dyn Query>)> = Vec::new();

    // Main text query — search filename and optionally content
    if options.match_mode == MatchMode::Standard && !options.query.is_empty() {
        let text_query = build_text_query(index, &options.query, options.search_content)?;
        subqueries.push((Occur::Must, text_query));
    }

    // Filter: container type
    if !options.container_types.is_empty() {
        let type_query = build_terms_or_query(fields.container_type, &options.container_types);
        subqueries.push((Occur::Must, type_query));
    }

    // Filter: extensions
    if !options.extensions.is_empty() {
        let ext_query = build_terms_or_query(fields.extension, &options.extensions);
        subqueries.push((Occur::Must, ext_query));
    }

    // Filter: categories
    if !options.categories.is_empty() {
        let cat_query = build_terms_or_query(fields.file_category, &options.categories);
        subqueries.push((Occur::Must, cat_query));
    }

    // Filter: specific container
    if let Some(ref cp) = options.container_path {
        let term = Term::from_field_text(fields.container_path, cp);
        let q = TermQuery::new(term, IndexRecordOption::Basic);
        subqueries.push((Occur::Must, Box::new(q)));
    }

    // Filter: size range
    if let Some(min) = options.min_size {
        let q = RangeQuery::new_u64_bounds(
            "size".to_string(),
            Bound::Included(min),
            Bound::Included(u64::MAX),
        );
        subqueries.push((Occur::Must, Box::new(q)));
    }
    if let Some(max) = options.max_size {
        let q = RangeQuery::new_u64_bounds(
            "size".to_string(),
            Bound::Included(0),
            Bound::Included(max),
        );
        subqueries.push((Occur::Must, Box::new(q)));
    }

    // Filter: exclude directories
    if !options.include_dirs {
        let dir_term = Term::from_field_u64(fields.is_dir, 0);
        let q = TermQuery::new(dir_term, IndexRecordOption::Basic);
        subqueries.push((Occur::Must, Box::new(q)));
    }

    if subqueries.is_empty() {
        // No filters, no query → return all docs
        Ok(Box::new(AllQuery))
    } else if subqueries.len() == 1 {
        subqueries
            .pop()
            .map(|(_, query)| query)
            .ok_or_else(|| "Search query builder lost its single filter".to_string())
    } else {
        Ok(Box::new(BooleanQuery::new(subqueries)))
    }
}

/// Tantivy parses "A AND NOT B" as a required A and a required
/// negative-only subquery. Give each such subquery a positive universe
/// so that its exclusions produce a complement instead of zero matches.
fn with_negative_universe(query: &dyn Query) -> Box<dyn Query> {
    let Some(boolean) = query.downcast_ref::<BooleanQuery>() else {
        return query.box_clone();
    };
    let mut clauses: Vec<_> = boolean
        .clauses()
        .iter()
        .map(|(occur, child)| (*occur, with_negative_universe(child.as_ref())))
        .collect();
    if !clauses.is_empty() && clauses.iter().all(|(occur, _)| *occur == Occur::MustNot) {
        clauses.push((Occur::Must, Box::new(AllQuery)));
    }
    Box::new(BooleanQuery::new(clauses))
}

/// Build the text query for the user's search string.
/// Searches across filename and optionally content fields with boosting.
fn build_text_query(
    index: &SearchIndex,
    query_str: &str,
    search_content: bool,
) -> Result<Box<dyn Query>, String> {
    let fields = &index.fields;

    let search_fields = if search_content {
        vec![
            fields.filename,
            fields.entry_path,
            fields.content,
            fields.artifact,
        ]
    } else {
        vec![fields.filename, fields.entry_path]
    };

    let mut parser = QueryParser::for_index(&index.index, search_fields);

    // Boost filename matches over content matches
    parser.set_field_boost(fields.filename, 3.0);
    parser.set_field_boost(fields.entry_path, 1.5);
    if search_content {
        parser.set_field_boost(fields.content, 1.0);
    }

    // Enable fuzzy search for typo tolerance (1 edit distance)
    parser.set_field_fuzzy(fields.filename, true, 1, true);

    let query = match parser.parse_query(query_str) {
        Err(tantivy::query::QueryParserError::AllButQueryForbidden) => {
            parser.parse_query(&format!("* AND ({query_str})"))
        }
        parsed => parsed,
    }
    .map_err(|e| format!("Failed to parse query '{}': {}", query_str, e))?;
    let query = with_negative_universe(query.as_ref());

    if !search_content {
        // Default fields alone do not prevent explicit field selectors.
        let mut forbidden = false;
        query.query_terms(&mut |term, _| {
            forbidden |= term.field() == fields.content || term.field() == fields.artifact;
        });
        // Range queries may not visit individual terms.
        if forbidden
            || query_str
                .split([' ', '\t', '\n', '\r', '(', '-', '+'])
                .any(|s| s.starts_with("content:") || s.starts_with("artifact:"))
        {
            return Err("Enable content search before using content or artifact fields".into());
        }
    }
    Ok(query)
}

/// Build an OR query from multiple string terms for a STRING field.
fn build_terms_or_query(field: tantivy::schema::Field, values: &[String]) -> Box<dyn Query> {
    let subqueries: Vec<(Occur, Box<dyn Query>)> = values
        .iter()
        .map(|v| {
            let term = Term::from_field_text(field, &v.to_lowercase());
            let q: Box<dyn Query> = Box::new(TermQuery::new(term, IndexRecordOption::Basic));
            (Occur::Should, q)
        })
        .collect();
    Box::new(BooleanQuery::new(subqueries))
}

// =============================================================================
// Helpers
// =============================================================================

/// Extract a text field value from a Tantivy document.
fn get_text(doc: &tantivy::TantivyDocument, field: tantivy::schema::Field) -> String {
    doc.get_first(field)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// Count facets from result hits.
fn count_facets<F>(hits: &[SearchHit], key_fn: F) -> Vec<FacetCount>
where
    F: Fn(&SearchHit) -> &str,
{
    let mut counts: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
    for hit in hits {
        let key = key_fn(hit).to_string();
        if !key.is_empty() {
            *counts.entry(key).or_insert(0) += 1;
        }
    }
    let mut result: Vec<FacetCount> = counts
        .into_iter()
        .map(|(label, count)| FacetCount { label, count })
        .collect();
    result.sort_by_key(|entry| std::cmp::Reverse(entry.count));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search_options_for_test() -> SearchOptions {
        SearchOptions {
            query: String::new(),
            limit: DEFAULT_SEARCH_LIMIT,
            cursor: None,
            match_mode: MatchMode::Standard,
            case_sensitive: false,
            content_only: false,
            container_types: Vec::new(),
            extensions: Vec::new(),
            categories: Vec::new(),
            min_size: None,
            max_size: None,
            include_dirs: false,
            search_content: true,
            container_path: None,
        }
    }

    #[test]
    fn search_result_limits_are_bounded() {
        assert_eq!(normalized_search_limit(0), 1);
        assert_eq!(normalized_search_limit(25), 25);
        assert_eq!(
            normalized_search_limit(DEFAULT_SEARCH_LIMIT),
            DEFAULT_SEARCH_LIMIT
        );
        assert_eq!(
            normalized_search_limit(MAX_SEARCH_RESULTS + 1),
            MAX_SEARCH_RESULTS
        );
        assert_eq!(normalized_search_limit(usize::MAX), MAX_SEARCH_RESULTS);
    }

    #[test]
    fn complete_pages_preserve_ties_filters_and_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let idx = SearchIndex::open_or_create(tmp.path()).unwrap();
        for n in 0..321 {
            idx.add_document(
                &n.to_string(),
                "case",
                "e01",
                "a/test.txt",
                "test.txt",
                "txt",
                "",
                1,
                0,
                n % 3 == 0,
                "text",
            )
            .unwrap();
            if n == 150 {
                idx.commit().unwrap();
            }
        }
        idx.commit().unwrap();
        idx.reader.reload().unwrap();
        let mut o = search_options_for_test();
        o.query = "test".into();
        o.limit = 10;
        let mut ids = std::collections::HashSet::new();
        loop {
            let r = search(&idx, &o).unwrap();
            assert_eq!(r.total_hits, 214);
            assert_eq!(r.hits.len(), 10.min(214 - ids.len()));
            for h in r.hits {
                assert!(!h.is_dir && ids.insert(h.doc_id));
            }
            if r.next_cursor.is_none() {
                break;
            }
            o.cursor = r.next_cursor;
        }
        assert_eq!(ids.len(), 214);
        o.include_dirs = true;
        assert!(search(&idx, &o).is_err());
        o.include_dirs = false;
        idx.delete_container("case").unwrap();
        idx.commit().unwrap();
        idx.reader.reload().unwrap();
        assert!(search(&idx, &o).is_err());
        o.cursor = None;
        assert_eq!(search(&idx, &o).unwrap().total_hits, 0);
    }

    fn fixture() -> (tempfile::TempDir, SearchIndex) {
        let tmp = tempfile::tempdir().unwrap();
        let idx = SearchIndex::open_or_create(tmp.path()).unwrap();
        for (id, name, text) in [
            ("a", "case.txt", "Blue Moon café ab7 & <tag>"),
            ("b", "sample.txt", "blue\nmoon CAFÉ ab8"),
            ("c", "Blues.txt", "moonblue moon cafe ab98"),
            ("d", "Blue.txt", "moon"),
            ("e", "other.log", "Bluebell\nBlack Moon"),
        ] {
            idx.add_with_coverage(
                id,
                "sample.E01",
                "e01",
                name,
                name,
                "txt",
                text,
                text.len() as u64,
                0,
                false,
                "text",
                "extracted",
                "artifactmarker",
            )
            .unwrap();
        }
        idx.commit().unwrap();
        idx.reader.reload().unwrap();
        (tmp, idx)
    }

    #[test]
    fn coverage_group_has_a_safe_preview_without_claiming_a_keyword_match() {
        let (_tmp, idx) = fixture();
        idx.add_with_coverage(
            "scan",
            "case.ad1",
            "ad1",
            "x.png",
            "x.png",
            "png",
            &format!("<b>Invoice</b> {}", "Å".repeat(1000)),
            512,
            0,
            false,
            "image",
            "ocr",
            "",
        )
        .unwrap();
        idx.commit().unwrap();
        idx.reader.reload().unwrap();
        let mut options = search_options_for_test();
        options.query = "coverage:ocr".into();
        let hits = search(&idx, &options).unwrap().hits;
        assert_eq!(hits.len(), 1);
        assert!(!hits[0].content_match && !hits[0].artifact_match);
        assert!(hits[0].snippet.starts_with("&lt;b&gt;Invoice&lt;/b&gt;"));
        assert!(hits[0].snippet.chars().count() <= 530);
    }

    #[test]
    fn literal_modes_preserve_case_boundaries_and_content_scope() {
        let (_tmp, idx) = fixture();
        let mut options = search_options_for_test();
        options.content_only = true;
        for (mode, q, case, expected) in [
            (MatchMode::WholeWord, "Blue", false, "ab"),
            (MatchMode::WholeWord, "Blue", true, "a"),
            (MatchMode::WholeWord, "CAFÉ", false, "ab"),
            (MatchMode::Substring, "é", true, "a"),
            (MatchMode::Substring, "blue", false, "abce"),
            // The end of "moonblue moon" is a literal substring too.
            (MatchMode::Substring, "Blue Moon", false, "ac"),
            (MatchMode::Phrase, "Blue Moon", false, "ab"),
            (MatchMode::Phrase, "Blue Moon", true, "a"),
            (MatchMode::Wildcard, "Bl*Moon", true, "ae"),
            (MatchMode::Wildcard, "ab?", false, "abc"),
            (MatchMode::Regex, r"ab\d\b", false, "ab"),
            (MatchMode::Substring, "artifactmarker", false, ""),
        ] {
            options.match_mode = mode;
            options.query = q.into();
            options.case_sensitive = case;
            let results = search(&idx, &options).unwrap();
            assert_eq!(results.total_hits, expected.len() as u64, "{q}");
            let mut ids = results
                .hits
                .iter()
                .map(|h| h.doc_id.as_str())
                .collect::<Vec<_>>();
            ids.sort_unstable();
            assert_eq!(ids.join(""), expected, "{q}");
            for h in results.hits {
                assert!(h.content_match && h.snippet.contains("<b>"));
                assert!(!h.snippet.contains("<tag>"));
                assert_eq!(h.coverage, "extracted");
            }
        }
        options.query = "Blue".into();
        options.content_only = false;
        options.search_content = false;
        options.match_mode = MatchMode::WholeWord;
        let r = search(&idx, &options).unwrap();
        assert_eq!(r.total_hits, 1);
        assert_eq!(r.hits[0].doc_id, "d");
        assert!(!r.hits[0].content_match);
    }

    #[test]
    fn standard_boolean_queries_preserve_artifact_and_text_distinction() {
        let (_tmp, idx) = fixture();
        let mut o = search_options_for_test();
        for (q, count) in [
            ("content:blue AND content:moon", 2),
            ("content:blue OR content:moon", 5),
            ("content:moon AND NOT content:blue", 3),
            ("NOT content:blue", 3),
            ("content:moon AND NOT (content:blue OR content:cafe)", 2),
            ("artifactmarker", 5),
            ("content:artifactmarker", 0),
            ("filename:bluu", 2),
        ] {
            o.query = q.into();
            assert_eq!(search(&idx, &o).unwrap().total_hits, count, "{q}");
        }
    }

    #[test]
    fn explicit_artifact_and_content_fields_respect_the_search_scope() {
        let (_tmp, idx) = fixture();
        let mut o = search_options_for_test();
        o.query = "artifact:artifactmarker".into();
        let r = search(&idx, &o).unwrap();
        assert!(r.hits.iter().all(|h| h.artifact_match && !h.content_match));
        o.search_content = false;
        assert!(search(&idx, &o).is_err());
        o.query = "content:blue".into();
        assert!(search(&idx, &o).is_err());
    }

    #[test]
    fn cached_stored_matches_are_bound_to_versions_and_the_search_expression() {
        let (_tmp, idx) = fixture();
        let mut o: SearchOptions = serde_json::from_value(serde_json::json!({
            "query":"moon","matchMode":"wholeWord","contentOnly":true,"limit":1
        }))
        .unwrap();
        let first = search(&idx, &o).unwrap();
        assert_eq!(first.total_hits, 5);
        o.limit = 4;
        o.cursor = first.next_cursor;
        let rest = search(&idx, &o).unwrap();
        assert_eq!(first.snapshot, rest.snapshot);
        assert_eq!(rest.total_hits, 5);
        assert_eq!(rest.hits.len(), 4);
        assert!(rest.next_cursor.is_none());
        assert!(rest.hits.iter().all(|h| h.doc_id != first.hits[0].doc_id));
        o.case_sensitive = true;
        assert!(search(&idx, &o).is_err());
        o.case_sensitive = false;
        idx.delete_container("sample.E01").unwrap();
        idx.commit().unwrap();
        idx.reader.reload().unwrap();
        assert!(search(&idx, &o).is_err());
        o.cursor = None;
        assert_eq!(search(&idx, &o).unwrap().total_hits, 0);
    }

    #[test]
    fn long_terms_and_single_characters_bypass_the_standard_tokenizer() {
        let (_tmp, idx) = fixture();
        let text = format!("{}日", "x".repeat(80));
        idx.add_document(
            "long",
            "sample.E01",
            "e01",
            "x.txt",
            "x.txt",
            "txt",
            &text,
            text.len() as u64,
            0,
            false,
            "text",
        )
        .unwrap();
        idx.commit().unwrap();
        idx.reader.reload().unwrap();
        let mut o = search_options_for_test();
        o.content_only = true;
        o.match_mode = MatchMode::Substring;
        for q in [text, "日".to_string()] {
            o.query = q;
            assert_eq!(search(&idx, &o).unwrap().total_hits, 1);
        }
        o.query = "x".repeat(MAX_SEARCH_QUERY_CHARS + 1);
        assert!(search(&idx, &o).is_err());
        o.query = "(".into();
        o.match_mode = MatchMode::Regex;
        assert!(search(&idx, &o).is_err());
    }

    #[test]
    fn normalized_search_options_bounds_query_filters_and_limit() {
        let mut options = search_options_for_test();
        options.query = format!("  {}  ", "q".repeat(MAX_SEARCH_QUERY_CHARS + 32));
        options.limit = usize::MAX;
        options.container_types = vec![
            " AD1 ".to_string(),
            "ad1".to_string(),
            String::new(),
            " ".to_string(),
            "E01".to_string(),
        ];
        options.extensions = (0..(MAX_SEARCH_FILTER_VALUES + 10))
            .map(|index| format!("EXT{index}"))
            .collect();
        options.categories = vec!["document".repeat(MAX_SEARCH_FILTER_VALUE_CHARS + 1)];
        options.container_path = Some(format!(
            "  /case/{}  ",
            "x".repeat(MAX_SEARCH_FILTER_VALUE_CHARS + 32)
        ));

        let bounded = normalized_search_options(&options);

        assert_eq!(bounded.query.chars().count(), MAX_SEARCH_QUERY_CHARS);
        assert_eq!(bounded.limit, MAX_SEARCH_RESULTS);
        assert_eq!(bounded.container_types, vec!["ad1", "e01"]);
        assert_eq!(bounded.extensions.len(), MAX_SEARCH_FILTER_VALUES);
        assert_eq!(
            bounded.categories[0].chars().count(),
            MAX_SEARCH_FILTER_VALUE_CHARS
        );
        assert_eq!(
            bounded.container_path.as_deref().unwrap().chars().count(),
            MAX_SEARCH_FILTER_VALUE_CHARS
        );
    }

    #[test]
    fn normalized_search_options_treats_whitespace_as_empty() {
        let mut options = search_options_for_test();
        options.query = " \n\t ".to_string();
        options.container_path = Some(" \t ".to_string());
        options.extensions = vec![" ".to_string()];

        let bounded = normalized_search_options(&options);

        assert!(bounded.query.is_empty());
        assert!(bounded.container_path.is_none());
        assert!(bounded.extensions.is_empty());
    }

    #[test]
    fn search_input_truncation_is_unicode_safe_and_has_no_suffix() {
        let value = "åß∂ƒ".repeat(MAX_SEARCH_QUERY_CHARS);

        let truncated = truncate_input_chars(&value, 3);

        assert_eq!(truncated, "åß∂");
        assert!(!truncated.contains(SEARCH_TRUNCATED_SUFFIX));
    }

    #[test]
    fn snippet_truncation_is_bounded_with_suffix() {
        let value = "é".repeat(MAX_SEARCH_SNIPPET_CHARS + 128);

        let truncated = bounded_snippet_html(value);

        assert_eq!(truncated.chars().count(), MAX_SEARCH_SNIPPET_CHARS);
        assert!(truncated.ends_with(SEARCH_TRUNCATED_SUFFIX));
    }
}
