# Search Architecture

> **Engine:** Tantivy 0.22 (Rust full-text search)  
> **Scope:** Filenames, paths, metadata, and optionally file content across all evidence containers  
> **Index location:** `<project>.ffxdb-index/` (MmapDirectory, alongside the `.ffxdb` database)

---

## Table of Contents

1. [Overview](#overview)
2. [Index Schema](#index-schema)
3. [Index Lifecycle](#index-lifecycle)
4. [Container Crawlers](#container-crawlers)
5. [Content Extraction Pipeline](#content-extraction-pipeline)
6. [Query Engine](#query-engine)
7. [Frontend Integration](#frontend-integration)
8. [FTS5 (SQLite) — Complementary Search](#fts5-sqlite--complementary-search)
9. [Key Files](#key-files)

---

## Overview

CORE-FFX has a **two-tier search system**:

| Engine | Scope | Use Case |
|--------|-------|----------|
| **Tantivy** (this doc) | Evidence container contents — filenames, paths, file content | Primary cross-container search |
| **FTS5** (SQLite) | Notes, bookmarks, activity log text | Annotation and audit trail search |

Tantivy indexes are **per-project, per-window**. Each Tauri window can have an independent search index. Indexes are stored as memory-mapped files in a directory alongside the project database.

```text
my-project.cffx          ← project file (JSON)
my-project.ffxdb          ← SQLite database (FTS5 tables inside)
my-project.ffxdb-index/   ← Tantivy index directory (MmapDirectory)
```

---

## Index Schema

The Tantivy index has **13 fields**:

| Field | Tantivy Type | Options | Purpose |
|-------|-------------|---------|---------|
| `doc_id` | STRING | STORED | Unique ID: `{container_path}:{entry_path}` |
| `container_path` | STRING | STORED | Source container file path |
| `container_type` | STRING | STORED | `ad1`, `e01`, `l01`, `archive`, `raw`, `disk` |
| `entry_path` | TEXT | STORED, tokenized (freqs + positions) | Full path within container |
| `filename` | TEXT | STORED, tokenized (freqs + positions) | Filename only — **boosted 3× in queries** |
| `extension` | STRING | STORED | Lowercase file extension |
| `content` | TEXT | STORED, tokenized with positions | Extracted text, also used for literal searches and excerpts |
| `artifact` | TEXT | STORED, tokenized | Derived file and binary metadata |
| `coverage` | STRING | STORED | One extraction status per indexed entry |
| `size` | u64 | INDEXED, STORED, FAST | File size in bytes |
| `modified` | i64 | INDEXED, STORED, FAST | Last modified timestamp (Unix seconds) |
| `is_dir` | u64 | INDEXED, STORED | 0 = file, 1 = directory |
| `file_category` | STRING | STORED | Classified category (see below) |

### File Categories (16)

Every indexed file is classified into one of 16 categories by `classify_extension()`:

| Category | Extensions |
|----------|-----------|
| `document` | pdf, doc, docx, odt, rtf, pages |
| `spreadsheet` | xls, xlsx, ods, csv, tsv, numbers |
| `presentation` | ppt, pptx, odp, key |
| `email` | eml, msg, mbox, pst, ost |
| `code` | py, js, ts, rs, c, cpp, java, go, rb, php, swift, kt, cs, sh, bat, ps1, sql, r, m |
| `config` | json, xml, yaml, yml, toml, ini, cfg, conf, env, plist |
| `text` | txt, log, md, rst, tex, readme, changelog, license |
| `markup` | html, htm, xhtml, css, scss, less, svg |
| `image` | jpg, jpeg, png, gif, bmp, tiff, webp, ico, heic, heif, raw, cr2, nef, dng |
| `audio` | mp3, wav, flac, aac, ogg, wma, m4a, aiff |
| `video` | mp4, avi, mkv, mov, wmv, flv, webm, m4v, mpg, mpeg |
| `archive` | zip, 7z, rar, tar, gz, bz2, xz, dmg, iso |
| `database` | db, sqlite, sqlite3, mdb, accdb |
| `executable` | exe, dll, so, dylib, app, msi, deb, rpm, dmg |
| `forensic` | e01, ex01, l01, ad1, aff, aff4, raw, dd, img |
| `registry` | reg, dat |
| `other` | everything else |

### Text Eligibility

A names-only pass records the path, category and file metadata. Content indexing also checks extensions, known database names and file signatures. Some formats have separate eligibility checks even when the category usually contains binary data.

---

## Index Lifecycle

The search hook opens the project index and calls `search_index_all` when the evidence scan finishes. A completed inventory can be reused only for the same mode, extraction version and set of image parts. An inventory records file identity, modification times and sizes. Verify hashes separately.

An unchanged all-E01 content index from version 6 can upgrade to version 7 by rereading newly supported files and previous read failures. CORE checks the stored container, path and document identity before using an entry, stages the replacements, and checks the inventory again before commit. Cancellation or changed evidence rolls back the staged upgrade. Other sources, including mixed E01 and AD1 projects, use the full crawler. An explicit content rebuild always rereads the evidence. The macOS Vision extractor uses its own inventory version.

### Global Registry

`SEARCH_INDEXES` is a `LazyLock<Mutex<HashMap<String, Arc<SearchIndex>>>>` keyed by **Tauri window label**. This supports multi-window project isolation — each window has its own index.

### SearchIndex Operations

| Method | Description |
|--------|-------------|
| `open_or_create(path)` | Opens existing index or creates new one. MmapDirectory, 50 MB writer heap budget. |
| `add_document(...)` | Upserts a document (delete by `doc_id` term + add). |
| `commit()` | Commits pending writes. Reader reloads on `OnCommitWithDelay`. |
| `delete_container(path)` | Deletes all documents from a specific container. |
| `destroy()` | Deletes the entire index directory from disk. |
| `stats()` | Returns document count + approximate disk size. |

---

## Container Crawlers

Each container format has a dedicated crawler that enumerates all files and directories:

| Crawler | Container Type | Method |
|---------|---------------|--------|
| `crawl_ad1` | AD1 | `ad1::get_root_children_v2` + recursive `get_children_at_addr_v2` |
| `crawl_l01` | L01 | `ewf::parse_l01_file_tree` → iterate flat entry list |
| `crawl_archive` | ZIP, 7z, TAR, RAR, ISO | `archive::libarchive_list_all` |
| `crawl_vfs_ewf` | E01/Ex01 | `EwfVfs::open` + recursive `readdir`/`getattr` |
| `crawl_vfs_raw` | Raw/DD | `RawVfs::open_filesystem` + recursive `readdir`/`getattr` |
| `crawl_disk_files` | Filesystem | `std::fs` recursive directory walk |

Each crawler produces a `Vec<CrawledEntry>`:

```rust
struct CrawledEntry {
    doc_id: String,           // "{container_path}:{entry_path}"
    container_path: String,
    container_type: String,
    entry_path: String,
    filename: String,
    extension: String,
    size: u64,
    modified: i64,
    is_dir: bool,
    category: String,         // from classify_extension()
    text_eligible: bool,      // from is_text_eligible()
}
```

### Container Type Auto-Detection

The indexer detects container type by calling format-specific detection functions in priority order:

```text
is_ad1() → is_l01() → is_archive() → is_ewf() → is_raw() → skip
```

---

## Content Extraction Pipeline

Choose **Index file contents** to index evidence text. Keep the index and saved OCR pages with the case because they may contain sensitive evidence text.

The default reader accepts up to 10 MiB of input and indexes up to 256 KiB of text per file. Plain files can contribute an initial text prefix above this input limit. On sources with direct range access, selected mail, database, event log and document readers can index up to 2 MiB of text per file. Individual formats have additional limits.

- Mail and Office readers cache up to 32 windows of 64 KiB each. These readers and the SQLite and EVTX readers limit cumulative reads to 256 MiB per pass. A seek past 4 GiB is possible without reading the preceding bytes. Archive members that require full expansion retain smaller input limits.
- Office XML extraction reads selected package members within a 32 MiB expansion budget. It checks the selected member's decoded length and CRC even if the text cap is reached early. Legacy Office extraction reads selected compound streams.
- On supported Macs, CORE samples large PDFs up to 1 GiB. The viewer requests pages on demand. PDF.js can still reserve memory proportional to the document length. **Page OCR** checks the complete document digest for saved page results. Select a range of up to 250 pages to extend the initial sample. In a narrow pane, switch between **PDF** and **Recognized text** to compare the same page.

### Coverage and review

Open **Coverage** to filter the entire inventory by status. **Restore search** returns to the previous query, source and filters. Select **Show indexed excerpt** to inspect or copy the available text, then **Open original** to check the file. A coverage sample in a result is distinct from a matched keyword. Exports retain the coverage status and separate content and metadata match flags.

To search within a group, combine the coverage filter and a content term, such as `coverage:mail AND content:secured`. Choose **Bookmark** on selected results to retain the query and file paths. The report wizard includes the query alongside the examiner's notes. A coverage-only selection does not assert a content match. Review the wording and confirm any OCR transcription in the original before exporting.

When a completed v6 or v7 content index covers only unchanged E01 sources, CORE can reuse the inventory and read newly supported formats and previously unreadable files. A pending search runs when indexing finishes. During a staged upgrade, stopping leaves the earlier index available. **Retry indexing** performs a full rebuild from the discovered evidence. If a segment changes, rescan the evidence first.

**Index read failures** count paths that failed during the reads attempted by the indexer. For AD1, open **Check embedded file hashes** on the project dashboard and select **Verify embedded files** to read whole files. A short read validates every compressed block it touches. Other blocks can still be damaged. The check distinguishes unreadable files from readable files with mismatched digests and lists up to 512 read errors with offsets. Verify the acquisition separately against its original reference.

| Query | Scope and limitations |
|---|---|
| `coverage:forensic` | Selected values from up to 4,096 records per EVTX log, paths and strings from Windows shortcuts and Jump Lists, executable and resource names from uncompressed Prefetch, and selected SQLite columns. The read-only SQLite VFS reads the main file directly. It omits WAL and journal changes, views, virtual tables and sensitive fields such as cookie values. |
| `coverage:mail` | Selected subject, address and message fields from EML, MBOX, Outlook MSG, Unicode v23 PST and unencrypted v36 OST/PST stores. Up to 4,096 messages. Complex nodes, attachments and RTF-only bodies can be absent. Terms may occur in different fields or messages within a matching file. |
| `coverage:legacy` | Word, Excel and PowerPoint files and templates with older extensions. The parser distinguishes binary Office documents, ZIP-based Office XML and disguised Word RTF. Embedded objects and some stories or cells can be absent. |
| `coverage:ocr` | Approximate text from local macOS Vision. CORE samples up to three pages from a large PDF or a smaller PDF without usable text, up to three TIFF frames, or the first eligible raster image. Verify handwriting, identifiers and equations against the original. |
| `coverage:ocr_skipped` | Raster images with a long edge under 320 pixels, a short edge under 48 pixels or fewer than 40,000 pixels. Raster images over 40 megapixels or 16,384 pixels per edge count as oversized. |
| `coverage:ocr_empty`, `coverage:ocr_failed`, `coverage:ocr_unavailable` | Recognition returned no usable text, failed or timed out, or the recognition service was unavailable. These entries need manual review. |
| `coverage:unreadable` | A read failed. A successful directory scan or readable header cannot establish that every compressed block is readable. Check the source and its segments before retrying. |

These groups count files or paths, including aliases. They do not count individual messages or events. Other parsers cover plain text and markup, XML Office documents, embedded PDF text, RTF, EML, MBOX and property lists. Coverage can also indicate partial, encrypted, oversized, unsupported, empty or failed content. A zero-result search cannot exclude a term in omitted data.

---

## Query Engine

### Search Options

```typescript
interface SearchOptions {
  query: string;             // User search text
  limit?: number;            // Max results (default: 100)
  containerTypes?: string[]; // Filter: ["ad1", "e01", ...]
  extensions?: string[];     // Filter: ["pdf", "docx", ...]
  categories?: string[];     // Filter: ["document", "email", ...]
  minSize?: number;          // Min file size (bytes)
  maxSize?: number;          // Max file size (bytes)
  includeDirs?: boolean;     // Include directories (default: false)
  searchContent?: boolean;   // Search file content (default: true)
  containerPath?: string;    // Restrict to specific container
}
```

### Query Building

Queries are built as a **BooleanQuery** combining a text sub-query with filter clauses:

```text
BooleanQuery(Must)
  ├── TextQuery (Must) — the user's search terms
  │   └── QueryParser across 3 fields with boosting:
  │       filename  (boost 3.0)  ← highest priority
  │       entry_path (boost 1.5) ← path components
  │       content   (boost 1.0)  ← file body text
  │   + FuzzyTermQuery on filename (1 edit distance)
  │
  ├── ContainerType filter (Should) — OR across selected types
  ├── Extension filter (Should) — OR across selected extensions
  ├── Category filter (Should) — OR across selected categories
  ├── ContainerPath filter (Must) — exact match if specified
  ├── SizeRange filter (Must) — RangeQuery on size field
  └── DirExclusion filter (MustNot) — exclude is_dir=1 if !includeDirs
```

### Ranking

Results are ranked by **BM25** with the field boosts above. The filename field has 3× weight because forensic analysts typically search for specific filenames. The fuzzy search on filename (1 edit distance) catches typos.

### Snippets

Each `SearchHit` includes an HTML snippet with `<b>` highlighting:

1. **Content snippet** (preferred): If the query matched content, uses Tantivy's `SnippetGenerator` to extract the most relevant 150-character window
2. **Filename snippet** (fallback): If no content match, highlights the query terms in the filename

### Faceted Results

`SearchResults` includes aggregated counts for drill-down filtering:

```typescript
interface SearchResults {
  hits: SearchHit[];
  total_hits: number;
  elapsed_ms: number;
  category_counts: FacetCount[];     // [{value: "document", count: 42}, ...]
  container_type_counts: FacetCount[]; // [{value: "e01", count: 15}, ...]
}
```

Facets are computed from the result set (not the full index), so they reflect the current filter state.

---

## Frontend Integration

### Auto-Index Hook (`useSearchIndex`)

Located in `src/features/search/hooks/useSearchIndex.ts`, this hook:

1. **Opens** the search index when a project loads (`search_open_index`)
2. **Indexes all containers** when discovered files change (`search_index_all`)
3. **Closes** the index when a project closes (`search_close_index`)
4. **Listens** for `"search-index-progress"` events to track indexing state

### Search Flow (2-Tier)

The search handler in `useAppActions.ts` implements a 2-tier strategy:

1. **Tantivy query first** — calls `search_query` with the user's search options
2. **Fallback to in-memory filter** — if Tantivy returns no results or the index isn't ready, falls back to filename filtering against the discovered files list

### Frontend API (`src/features/search/api/search.ts`)

The search API provides typed command wrappers and a progress listener.

| Function | Tauri Command | Purpose |
|----------|--------------|---------|
| `openSearchIndex(dbPath)` | `search_open_index` | Open/create index |
| `closeSearchIndex()` | `search_close_index` | Close and remove from registry |
| `deleteSearchIndex(dbPath)` | `search_delete_index` | Destroy index directory |
| `getSearchIndexStats()` | `search_get_stats` | Document count + disk size |
| `indexContainer(path, content)` | `search_index_container` | Index one container |
| `indexAllContainers(paths, content)` | `search_index_all` | Index all containers |
| `rebuildSearchIndex(paths, content)` | `search_rebuild_index` | Clear + re-index everything |
| `searchQuery(options)` | `search_query` | Execute a search |
| `controlSearchIndex(action)` | `search_control_index` | Pause, resume or cancel indexing |
| `exportSearchResults(options, snapshot, destination)` | `search_export_results` | Write the selected search snapshot |
| `onIndexProgress(cb)` | — (event listener) | Listen for `"search-index-progress"` events |

The desktop panel on macOS can also query previously recognized PDF pages.
[RecognizedPages](../src/features/search/components/RecognizedPages.tsx) checks
the query and filters, then [the page API](../src/features/search/api/recognizedPages.ts)
passes the term, source paths and offset to
[`search_recognized_pages`](../src-tauri/src/search/page_search.rs).
[Examination navigation](../src/features/examination/components/navigation.ts)
connects a page hit to its source.

### Search UI Components

| Component | File | Purpose |
|-----------|------|---------|
| `SearchPanelComponent` | `src/features/search/components/SearchPanelComponent.tsx` | Main search panel (query input + results list) |
| `SearchFilters` | `src/features/search/components/SearchFilters.tsx` | Filter toggles (content search, container types) |
| `SearchResultItem` | `src/features/search/components/SearchResultItem.tsx` | Result row with snippet, content match badge |

---

## FTS5 (SQLite) — Complementary Search

The `.ffxdb` database includes **3 FTS5 virtual tables** for searching user-generated content:

| FTS5 Table | Source Table | Indexed Columns |
|-----------|-------------|-----------------|
| `fts_notes` | `notes` | target_path, title, content, tags |
| `fts_bookmarks` | `bookmarks` | target_path, label, description |
| `fts_activity_log` | `activity_log` | action, description, file_path, details |

FTS5 search is invoked via `project_db_search_fts` and is separate from the Tantivy search. It covers annotations, bookmarks, and the audit trail — data that lives in SQLite, not in evidence containers.

---

## Key Files

### Backend (Rust)

| File | Purpose |
|------|---------|
| `src-tauri/src/search/mod.rs` | Schema definition (12 fields), `SearchIndex` struct, global registry, `classify_extension()`, `is_text_eligible()` |
| `src-tauri/src/search/indexer.rs` | 6 container crawlers, content extraction (PDF/DOCX/EML/plist/RTF), `index_container()`, `rebuild_index()` |
| `src-tauri/src/search/query.rs` | `search()`, `SearchOptions`, `SearchResults`, `SearchHit`, BM25 + filters, snippet generation |
| `src-tauri/src/commands/search.rs` | Index lifecycle, indexing control, queries and result exports |

### Frontend (TypeScript)

| File | Purpose |
|------|---------|
| `src/features/search/api/search.ts` | Typed invoke wrappers + event listener |
| `src/features/search/hooks/useSearchIndex.ts` | Auto-index lifecycle hook |
| `src/app/hooks/useAppActions.ts` | 2-tier search handler (Tantivy → fallback) |
| `src/features/search/components/SearchPanelComponent.tsx` | Search panel UI |
| `src/features/search/components/SearchFilters.tsx` | Filter toggles |
| `src/features/search/components/SearchResultItem.tsx` | Result row rendering |

---

*Last updated: June 2025*
