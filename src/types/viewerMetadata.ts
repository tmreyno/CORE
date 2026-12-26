// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * ViewerMetadata - Unified metadata types emitted by specialized viewers
 *
 * Each viewer type can emit structured metadata to the right panel.
 * Uses a discriminated union pattern so the panel can render
 * type-specific tabs/sections.
 */

// =============================================================================
// File Info (always present when a file is being viewed)
// =============================================================================

export interface FileInfoMetadata {
  name: string;
  path: string;
  size: number;
  /** Extension without dot */
  extension?: string;
  /** Container the file lives in (AD1, E01, ZIP, etc.) */
  containerPath?: string;
  containerType?: string;
  /** Whether this is a disk file vs container entry */
  isDiskFile?: boolean;
  /** Whether this entry is from a VFS (E01/Raw) */
  isVfsEntry?: boolean;
  ntfs?: import("./vfs").NtfsMetadata;
  /** Whether this entry is from an archive */
  isArchiveEntry?: boolean;
  // --- Case document attributes (shown in right panel) ---
  /** Last modified timestamp (ISO 8601) — from CaseDocument */
  modified?: string | null;
  /** Case number extracted from filename — from CaseDocument */
  caseNumber?: string | null;
  /** Evidence ID extracted from filename — from CaseDocument */
  evidenceId?: string | null;
  /** Document type category — from CaseDocument */
  documentType?: string | null;
  /** File format label (PDF, DOCX, TXT, etc.) — from CaseDocument */
  format?: string | null;
}

// =============================================================================
// EXIF Metadata (from images)
// =============================================================================

export interface ExifMetadataSection {
  kind: "exif";
  // Camera
  make?: string;
  model?: string;
  software?: string;
  lensModel?: string;
  // Capture
  exposureTime?: string;
  fNumber?: string;
  iso?: number;
  focalLength?: string;
  flash?: string;
  // Timestamps
  dateTimeOriginal?: string;
  dateTimeDigitized?: string;
  dateTime?: string;
  gpsTimestamp?: string;
  // GPS
  gps?: {
    latitude: number;
    longitude: number;
    altitude?: number;
    latitudeRef: string;
    longitudeRef: string;
  };
  // Image
  width?: number;
  height?: number;
  orientation?: number;
  colorSpace?: string;
  // Forensic
  imageUniqueId?: string;
  ownerName?: string;
  serialNumber?: string;
  // Raw tags count
  rawTagCount?: number;
}

// =============================================================================
// Registry Hive Metadata (from Windows registry hive files)
// =============================================================================

export interface RegistryMetadataSection {
  kind: "registry";
  hiveName: string;
  hiveType: string;
  rootKeyName: string;
  totalKeys: number;
  totalValues: number;
  /** True when key/value counts were capped due to hive size limits */
  capped?: boolean;
  lastModified?: string;
  /** Currently selected key path */
  selectedKeyPath?: string;
  selectedKeyInfo?: {
    subkeyCount: number;
    valueCount: number;
    lastModified?: string;
    className?: string;
  };
}

// =============================================================================
// Database Metadata (from SQLite databases)
// =============================================================================

export interface DatabaseMetadataSection {
  kind: "database";
  path: string;
  pageSize: number;
  pageCount: number;
  sizeBytes: number;
  tableCount: number;
  tables: Array<{
    name: string;
    rowCount: number;
    columnCount: number;
    isSystem: boolean;
  }>;
  /** Currently selected table */
  selectedTable?: string;
}

// =============================================================================
// Binary Executable Metadata (PE/ELF/Mach-O)
// =============================================================================

export interface BinaryMetadataSection {
  kind: "binary";
  format: string;
  architecture?: string;
  entryPoint?: string;
  sectionCount?: number;
  importCount?: number;
  exportCount?: number;
  stringCount?: number;
  isStripped?: boolean;
  isDynamic?: boolean;
  compiler?: string;
  // PE-specific
  subsystem?: string;
  characteristics?: string[];
  isDriver?: boolean;
  driverType?: string;
  driverIndicators?: string[];
  versionInfo?: Record<string, string>;
  // Linux kernel module specific
  linuxModule?: {
    detected: boolean;
    names: string[];
    versions: string[];
    vermagic: string[];
    licenses: string[];
    authors: string[];
    descriptions: string[];
    aliases: string[];
    dependencies: string[];
    firmware: string[];
    signers: string[];
    signatures: string[];
  };
  // Timestamps
  compiledDate?: string;
}

// =============================================================================
// Email Metadata (EML/MBOX)
// =============================================================================

export interface EmailMetadataSection {
  kind: "email";
  subject?: string;
  from?: string;
  to?: string[];
  cc?: string[];
  date?: string;
  messageId?: string;
  inReplyTo?: string;
  contentType?: string;
  attachmentCount?: number;
  /** For MBOX files */
  messageCount?: number;
  /** Currently selected message index (MBOX) */
  selectedMessageIndex?: number;
}

// =============================================================================
// Plist Metadata (Apple property lists)
// =============================================================================

export interface PstMetadataSection {
  kind: "pst";
  displayName?: string;
  totalFolders?: number;
  selectedFolder?: string;
  messageCount?: number;
  selectedMessage?: string;
}

// =============================================================================
// Plist Metadata (Apple property lists) [continued]
// =============================================================================

export interface PlistMetadataSection {
  kind: "plist";
  format: string;
  entryCount: number;
  rootType: string;
  /** Notable keys found (e.g., CFBundleIdentifier) */
  notableKeys?: Array<{ key: string; value: string }>;
}

// =============================================================================
// Document Metadata (PDF, DOCX, etc.)
// =============================================================================

export interface DocumentMetadataSection {
  kind: "document";
  format: string;
  title?: string;
  author?: string;
  creator?: string;
  producer?: string;
  creationDate?: string;
  modificationDate?: string;
  pageCount?: number;
  wordCount?: number;
  encrypted?: boolean;
  keywords?: string[];
}

// =============================================================================
// Spreadsheet Metadata
// =============================================================================

export interface SpreadsheetMetadataSection {
  kind: "spreadsheet";
  format: string;
  sheetCount: number;
  sheets: Array<{ name: string; rowCount: number; columnCount: number }>;
  selectedSheet?: string;
}

// =============================================================================
// Office Document Metadata
// =============================================================================

export interface OfficeMetadataSection {
  kind: "office";
  format: string;
  title?: string;
  creator?: string;
  subject?: string;
  description?: string;
  created?: string;
  modified?: string;
  application?: string;
  pageCount?: number;
  wordCount?: number;
  charCount?: number;
  sectionCount: number;
  totalWords: number;
  totalChars: number;
  extractionComplete: boolean;
  warnings: string[];
}

// =============================================================================
// Archive Entry Metadata (ZIP, 7z, TAR, RAR entries)
// =============================================================================

export interface ArchiveMetadataSection {
  kind: "archive";
  /** Archive format (zip, 7z, tar, rar, etc.) */
  archiveFormat: string;
  /** Total entry count in the parent archive */
  totalEntries: number;
  /** Total file count (non-directory entries) */
  totalFiles: number;
  /** Total folder count (directory entries) */
  totalFolders: number;
  /** Archive file size on disk */
  archiveSize: number;
  /** Whether the archive is encrypted */
  encrypted: boolean;
  /** Entry-specific fields (when a specific entry is selected) */
  entryPath?: string;
  entryCompressedSize?: number;
  entryCrc32?: number;
  entryModified?: string;
}

// =============================================================================
// Unified ViewerMetadata
// =============================================================================

/** Discriminated union of all viewer-specific metadata sections */
export type ViewerMetadataSection =
  | ExifMetadataSection
  | RegistryMetadataSection
  | DatabaseMetadataSection
  | BinaryMetadataSection
  | EmailMetadataSection
  | PstMetadataSection
  | PlistMetadataSection
  | DocumentMetadataSection
  | SpreadsheetMetadataSection
  | OfficeMetadataSection
  | ArchiveMetadataSection;

/**
 * ViewerMetadata - Complete metadata emitted by ContainerEntryViewer
 *
 * Contains the always-present file info plus zero or more
 * viewer-specific metadata sections.
 */
export interface ViewerMetadata {
  /** Basic file information (always present) */
  fileInfo: FileInfoMetadata;
  /** Active viewer type identifier */
  viewerType: string;
  /** Viewer-specific metadata sections */
  sections: ViewerMetadataSection[];
}
