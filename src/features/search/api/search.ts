// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * Search Engine API — Tantivy full-text search.
 *
 * Provides typed wrappers for the 8 search Tauri commands:
 * - Index lifecycle (open, close, delete)
 * - Indexing (single container, all, rebuild)
 * - Query execution
 * - Index statistics
 */

import { listenForJob } from "@/infrastructure/tauri/jobEvents";
import { invoke } from "@/infrastructure/tauri/invoke";
import { type UnlistenFn } from "@tauri-apps/api/event";
import { isTauri } from "@/utils/platform";

// =============================================================================
// Types (mirror Rust search::query types)
// =============================================================================

/** A single search hit from the Tantivy index. */
export interface SearchHit {
  docId: string;
  containerPath: string;
  containerType: string;
  entryPath: string;
  filename: string;
  extension: string;
  size: number;
  modified: number;
  isDir: boolean;
  fileCategory: string;
  score: number;
  /** HTML snippet with `<mark>` highlighted matches */
  snippet: string;
  /** Whether this was a content match (vs filename/path match) */
  contentMatch: boolean;
  artifactMatch?: boolean;
  coverage?: string;
}

/** Search query options sent to the backend. */
export type MatchMode = "standard" | "wholeWord" | "phrase" | "substring" | "wildcard" | "regex";

export interface TantivySearchOptions {
  matchMode?: MatchMode;
  contentOnly?: boolean;
  caseSensitive?: boolean;
  query: string;
  limit?: number;
  cursor?: string;
  containerTypes?: string[];
  extensions?: string[];
  categories?: string[];
  minSize?: number;
  maxSize?: number;
  includeDirs?: boolean;
  searchContent?: boolean;
  containerPath?: string;
}

/** Aggregated search results. */
export interface SearchResults {
  hits: SearchHit[];
  snapshot?: string;
  totalHits: number;
  nextCursor?: string | null;
  elapsedMs: number;
  categoryCounts: FacetCount[];
  containerTypeCounts: FacetCount[];
}

/** Facet count for category or container type. */
export interface FacetCount {
  label: string;
  count: number;
}

/** Index-wide aggregate for one stored field value. */
export interface IndexFacetSummary {
  label: string;
  count: number;
  totalSizeBytes: number;
  contentIndexedDocs: number;
}

/** Index statistics. */
export interface Coverage {
  status: "empty" | "metadata_only" | "partial" | "indexed" | "unconfirmed" | "unavailable";
  total?: number;
  counts?: Record<string, number>;
  limited?: number;
  inventoryRecorded?: boolean;
  textLimitBytes?: number;
  streamTextLimitBytes?: number;
  sourceLimitBytes?: number;
}

export interface SourceCoverage {
  files: number;
  searchable: number;
  counts: Record<string, number>;
}

export interface IndexStats {
  bySource?: Record<string, SourceCoverage>;
  checkpointFiles?: number;
  coverage?: Coverage;
  /** Saved extraction mode, independent of how many files yielded text. */
  contentRequested?: boolean;
  numDocs: number;
  numSegments: number;
  indexSizeBytes: number;
  totalIndexedBytes: number;
  contentIndexedDocs: number;
  categoryCounts: IndexFacetSummary[];
  containerTypeCounts: IndexFacetSummary[];
  extensionCounts: IndexFacetSummary[];
}

/** Indexing progress event payload. */
export interface IndexProgress {
  /** Correlates each native update with the command that started it. */
  progressId?: string;
  resumed?: number;
  checkpointError?: boolean;
  containerPath: string;
  phase: IndexPhase;
  filesIndexed: number;
  filesTotal: number;
  contentExtracted: number;
  percent: number;
  currentFile: string;
}

export type IndexPhase =
  | "scanning"
  | "indexingMetadata"
  | "extractingContent"
  | "committing"
  | "done";

const EMPTY_INDEX_STATS: IndexStats = {
  numDocs: 0,
  numSegments: 0,
  indexSizeBytes: 0,
  totalIndexedBytes: 0,
  contentIndexedDocs: 0,
  categoryCounts: [],
  containerTypeCounts: [],
  extensionCounts: [],
};

const emptySearchResults = (): SearchResults => ({
  hits: [],
  totalHits: 0,
  elapsedMs: 0,
  categoryCounts: [],
  containerTypeCounts: [],
});

// =============================================================================
// Index Lifecycle
// =============================================================================

/**
 * Open or create a search index for the current project.
 * Called when a project is opened.
 */
export async function openSearchIndex(ffxdbPath: string): Promise<IndexStats> {
  if (!isTauri) {
    return { ...EMPTY_INDEX_STATS };
  }

  return invoke<IndexStats>("search_open_index", { ffxdbPath });
}

/** Control only the active indexing job for this window. */
export function controlSearchIndex(action: "pause" | "resume" | "cancel"): Promise<void> {
  return invoke("search_control_index", { action });
}

/** Close the search index for the current window. */
export async function closeSearchIndex(): Promise<void> {
  if (!isTauri) {
    return;
  }

  return invoke("search_close_index");
}

/** Delete the search index files from disk. */
export async function deleteSearchIndex(ffxdbPath: string): Promise<void> {
  if (!isTauri) {
    return;
  }

  return invoke("search_delete_index", { ffxdbPath });
}

/** Get index statistics. */
export async function getSearchIndexStats(): Promise<IndexStats> {
  if (!isTauri) {
    return { ...EMPTY_INDEX_STATS };
  }

  return invoke<IndexStats>("search_get_stats");
}

// =============================================================================
// Indexing
// =============================================================================

/**
 * Index a single container (metadata + optionally content).
 * Emits "search-index-progress" events.
 */
export async function indexContainer(
  containerPath: string,
  indexContent: boolean = false,
  progressId?: string,
): Promise<void> {
  if (!isTauri) {
    return;
  }

  return invoke("search_index_container", { containerPath, indexContent, progressId });
}

/**
 * Index all containers sequentially.
 * Emits "search-index-progress" events for each container.
 * A null result means the existing inventory was reused without changes.
 */
export async function indexAllContainers(
  containerPaths: string[],
  indexContent: boolean = false,
  progressId?: string,
): Promise<number | null> {
  if (!isTauri) {
    return null;
  }

  return invoke<number | null>("search_index_all", { containerPaths, indexContent, progressId });
}

/**
 * Rebuild the entire index from scratch.
 * Deletes existing data and re-indexes all containers.
 */
export async function rebuildSearchIndex(
  containerPaths: string[],
  indexContent: boolean = false,
  progressId?: string,
): Promise<void> {
  if (!isTauri) {
    return;
  }

  return invoke("search_rebuild_index", { containerPaths, indexContent, progressId });
}

// =============================================================================
// Search
// =============================================================================

/** Execute a search query against the Tantivy index. */
export async function searchQuery(
  options: TantivySearchOptions
): Promise<SearchResults> {
  if (!isTauri) {
    return emptySearchResults();
  }

  return invoke<SearchResults>("search_query", { options });
}

// =============================================================================
// Event Listeners
// =============================================================================

/** Listen for indexing progress events. */
export async function onIndexProgress(
  callback: (progress: IndexProgress) => void
): Promise<UnlistenFn> {
  if (!isTauri) {
    return () => {};
  }

  return listenForJob<IndexProgress>("search-index-progress", (event) => {
    callback(event.payload);
  });
}

export function exportSearchResults(options: TantivySearchOptions, snapshot: string, destination: string,
  scope: { projectId: string; sessionId: string }) {
  return invoke<{ path: string; totalHits: number; sha256: string }>("search_export_results", {
    options, snapshot, destination, scope,
  });
}
