// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * API Module Index
 * 
 * Re-exports typed Tauri command wrappers and API utilities.
 */

export {
  commands,
  containerCommands,
  hashCommands,
  databaseCommands,
  systemCommands,
  type OperationType,
  type RecoveryState,
  type NotificationType,
  type HashAlgorithm,
  type RecoveryOperation,
  type RecoveryStats,
  type FileRecord,
  type HashRecord,
  type VerificationRecord,
  type ExtractionItem,
  type HealthStatus,
} from './commands';

// File export API
export {
  exportFiles,
  formatDuration,
  calculateSpeed,
  type CopyProgress,
  type CopyResult,
  type ExportMetadata,
} from '../features/export/api/fileExport';

// Search engine API (Tantivy full-text search)
export {
  openSearchIndex,
  closeSearchIndex,
  deleteSearchIndex,
  getSearchIndexStats,
  indexContainer,
  indexAllContainers,
  rebuildSearchIndex,
  searchQuery,
  onIndexProgress,
  type SearchHit,
  type TantivySearchOptions,
  type SearchResults,
  type FacetCount,
  type IndexStats,
  type IndexProgress,
  type IndexPhase,
} from '../features/search/api/search';

// LZMA compression API
export {
  compressToLzma,
  decompressLzma,
  compressToLzma2,
  decompressLzma2,
  LZMA_COMPRESSION_LEVELS,
} from '../features/export/api/lzmaApi';
