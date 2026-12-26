// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { invoke } from "@/infrastructure/tauri/invoke";
import type { HashSourceInput, ExifMetadata, SourceAnalysisOptions, ViewerBinaryInfo, ViewerBinaryBase64Chunk, ViewerTextChunk, SourceAnalysis } from "./contracts";
import type { FileTypeInfo, ParsedMetadata } from "../types/viewer";

// =============================================================================
// Viewer / Source Analysis Commands
// =============================================================================

export const viewerCommands = {
  detectType: (path: string): Promise<FileTypeInfo> =>
    invoke<FileTypeInfo>("viewer_detect_type", { path }),

  detectTypeSource: (source: HashSourceInput): Promise<FileTypeInfo> =>
    invoke<FileTypeInfo>("viewer_detect_type_source", { source }),

  parseHeader: (path: string): Promise<ParsedMetadata> =>
    invoke<ParsedMetadata>("viewer_parse_header", { path }),

  parseHeaderSource: (source: HashSourceInput): Promise<ParsedMetadata> =>
    invoke<ParsedMetadata>("viewer_parse_header_source", { source }),

  /**
   * Analyze a local file for hex/data review.
   */
  analyzePath: (
    path: string,
    options?: SourceAnalysisOptions,
  ): Promise<SourceAnalysis> =>
    invoke<SourceAnalysis>("viewer_analyze_path", { path, options }),

  /**
   * Analyze a local file or container entry through the shared byte-source engine.
   */
  analyzeSource: (
    source: HashSourceInput,
    options?: SourceAnalysisOptions,
  ): Promise<SourceAnalysis> =>
    invoke<SourceAnalysis>("viewer_analyze_source", { source, options }),

  getBinaryInfo: (path: string): Promise<ViewerBinaryInfo> =>
    invoke<ViewerBinaryInfo>("viewer_get_binary_info", { path }),

  getBinaryInfoSource: (source: HashSourceInput): Promise<ViewerBinaryInfo> =>
    invoke<ViewerBinaryInfo>("viewer_get_binary_info_source", { source }),

  readBinaryBase64: (path: string): Promise<string> =>
    invoke<string>("viewer_read_binary_base64", { path }),

  readBinarySourceBase64: (source: HashSourceInput): Promise<string> =>
    invoke<string>("viewer_read_binary_source_base64", { source }),

  readTextSource: (
    source: HashSourceInput,
    offset: number,
    maxChars: number,
  ): Promise<ViewerTextChunk> =>
    invoke<ViewerTextChunk>("viewer_read_text_source", {
      source,
      offset,
      maxChars,
    }),

  readBinaryBase64Chunk: (
    path: string,
    offset: number,
    size: number,
  ): Promise<ViewerBinaryBase64Chunk> =>
    invoke<ViewerBinaryBase64Chunk>("viewer_read_binary_base64_chunk", {
      path,
      offset,
      size,
    }),

  readBinarySourceBase64Chunk: (
    source: HashSourceInput,
    offset: number,
    size: number,
  ): Promise<ViewerBinaryBase64Chunk> =>
    invoke<ViewerBinaryBase64Chunk>("viewer_read_binary_source_base64_chunk", {
      source,
      offset,
      size,
    }),
};

// =============================================================================
// Generic Document Commands
// =============================================================================

export const documentCommands = {
  read: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("document_read", { path }),

  readSource: <T = unknown>(source: HashSourceInput): Promise<T> =>
    invoke<T>("document_read_source", { source }),

  getMetadata: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("document_get_metadata", { path }),

  getMetadataSource: <T = unknown>(source: HashSourceInput): Promise<T> =>
    invoke<T>("document_get_metadata_source", { source }),

  detectContentFormat: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("detect_content_format", { path }),

  detectContentFormatSource: <T = unknown>(
    source: HashSourceInput,
  ): Promise<T> => invoke<T>("detect_content_format_source", { source }),
};

// =============================================================================
// Image / Metadata Commands
// =============================================================================

export const imageCommands = {
  /**
   * Extract EXIF metadata from a local image file.
   */
  extractExif: (path: string): Promise<ExifMetadata> =>
    invoke<ExifMetadata>("exif_extract", { path }),

  /**
   * Extract EXIF metadata from a local file or supported container entry.
   */
  extractExifSource: (source: HashSourceInput): Promise<ExifMetadata> =>
    invoke<ExifMetadata>("exif_extract_source", { source }),
};

// =============================================================================
// Binary Analysis Commands
// =============================================================================

export const binaryCommands = {
  /**
   * Analyze a PE/ELF/Mach-O binary from a local file path.
   */
  analyze: <T = unknown>(path: string): Promise<T> =>
    invoke<T>("binary_analyze", { path }),

  /**
   * Analyze a PE/ELF/Mach-O binary from a local file or supported container entry.
   */
  analyzeSource: <T = unknown>(source: HashSourceInput): Promise<T> =>
    invoke<T>("binary_analyze_source", { source }),
};
