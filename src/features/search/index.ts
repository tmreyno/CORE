// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

// Types
export type {
  SearchFilter,
  SearchResult,
  SavedSearch,
  UseSearchOptions,
  SearchPanelProps,
} from "./types";

// Hook
export { useSearch } from "./hooks/useSearch";

// Components
export { SearchPanel } from "./components/SearchPanelComponent";
export { SearchFilters } from "./components/SearchFilters";
export { SearchHistory } from "./components/SearchHistory";
export { SearchResultItem } from "./components/SearchResultItem";
export { SearchEmptyStates } from "./components/SearchEmptyStates";
export { useSearchIndex } from "./hooks/useSearchIndex";
export { searchQuery } from "./api/search";
