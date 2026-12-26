// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * Shared types for the search system (hook, panel, sub-components).
 */

export interface SearchFilter {
  matchMode?: import("./api/search").MatchMode;
  contentOnly?: boolean;
  source?: "records" | "evidence";
  containerPath?: string;
  /** Filter by file type extension */
  fileTypes?: string[];
  /** Filter by size range (in bytes) */
  sizeRange?: { min?: number; max?: number };
  /** Filter by date range */
  dateRange?: { start?: Date; end?: Date };
  /** Include directories */
  includeDirs?: boolean;
  /** Include hidden files */
  includeHidden?: boolean;
  /** Search in file content */
  searchContent?: boolean;
  /** Case sensitive search */
  caseSensitive?: boolean;
  /** Regex search */
  useRegex?: boolean;
}

export interface SearchResult {
  /** Unique ID */
  id: string;
  /** File path (or entry path within container) */
  path: string;
  /** File name */
  name: string;
  /** Matched text context */
  matchContext?: string;
  pageNumber?: number;
  pageAddress?: {itemAddr?: number | null; dataAddr?: number | null};
  /** Line number if content search */
  lineNumber?: number;
  /** File size */
  size: number;
  /** Is directory */
  isDir: boolean;
  /** Match score for ranking */
  score: number;
  /** Container path if result is from within a container */
  containerPath?: string;
  /** Container type (ad1, zip, e01, etc.) */
  containerType?: string;
  /** Match type: "name", "path", or "both" */
  matchType?: string;
  coverage?: string;
}

export interface SavedSearch {
  id: string;
  name: string;
  query: string;
  filters: SearchFilter;
  createdAt: Date;
}

export interface UseSearchOptions {
  /** Debounce delay in ms */
  debounceMs?: number;
  /** Max search history items */
  maxHistory?: number;
  /** Explicit storage key. Without a key, queries stay in this panel only. */
  storageKey?: string;
  /** Read-only source for legacy saves without importing recent queries. */
  legacySavedKey?: string;
  /** Project data wins over profile-local saves, including an explicit empty list. */
  saved?: SavedSearch[];
  onSavedChange?: () => void;
}

export interface EvidencePage {
  snapshot?: string;
  options?: import("./api/search").TantivySearchOptions;
  totalHits: number;
  count: number;
  nextCursor?: string | null;
}

export interface EvidencePageRequest {
  cursor?: string;
  isCurrent?: () => boolean;
  report: (page: EvidencePage) => void;
}

export interface SearchPanelProps {
  projectKey?: string;
  projectPath?: string | null;
  sessionId?: string | null;
  onExportActivity?: import("@/features/projects/state/types").ActivityLogger["logActivity"];
  resumeSearch?: import("@/features/projects/state/reviewWorkspace").SearchResume;
  registerSearch?: (get: () => import("@/features/projects/state/reviewWorkspace").SearchResume) => void;
  onSearchChange?: (reason?: "saved") => void;
  sources?: string[];
  onBookmarkResults?: (results: SearchResult[], query: string) => void;
  searchIndex?: ReturnType<typeof import("./hooks/useSearchIndex").useSearchIndex>;
  /** Whether the panel is open */
  isOpen: boolean;
  /** Close handler */
  onClose: () => void;
  /** Search function - called with query and filters, should return results */
  onSearch: (query: string, filters: SearchFilter, warn?: (message: string) => void, page?: EvidencePageRequest) => Promise<SearchResult[]>;
  /** Called when a result is selected */
  onSelectResult: (result: SearchResult) => void;
  /** Placeholder text */
  placeholder?: string;
  /** Pre-fill search with this query when panel opens (e.g., from text selection) */
  initialQuery?: string;
  initialSource?: string;
  /** Called after initialQuery is consumed, so parent can clear it */
  onInitialQueryConsumed?: () => void;
}
