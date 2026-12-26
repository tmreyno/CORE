// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

// =============================================================================
// Type Definitions
// =============================================================================

/** Operation types for recovery */
export type OperationType =
  "hash_verification" | "extraction" | "indexing" | "scan";

/** Recovery operation states */
export type RecoveryState =
  "pending" | "in_progress" | "paused" | "completed" | "failed" | "cancelled";

/** Notification types */
export type NotificationType = "info" | "success" | "warning" | "error";

/** Hash algorithm types */
export type HashAlgorithm =
  | "MD5"
  | "SHA-1"
  | "SHA-256"
  | "SHA-512"
  | "BLAKE3"
  | "BLAKE2"
  | "XXH3"
  | "XXH64"
  | "CRC32";

/** Source-aware hash input for local files and container entries */
export interface HashSourceInput {
  path?: string;
  containerPath?: string;
  entryPath?: string;
  nestedArchivePath?: string;
  containerType?: string;
  size?: number;
  dataAddr?: number | null;
  itemAddr?: number | null;
}

/** Source-aware hash result */
export interface HashSourceResult {
  sourceRef: EvidenceSourceRef;
  sourceId: string;
  path?: string;
  containerPath?: string;
  entryPath?: string;
  containerType?: string;
  algorithm: string;
  hash: string;
  bytesHashed: number;
  durationMs: number;
  throughputMbs?: number;
}

export interface ExifGpsCoordinates {
  latitude: number;
  longitude: number;
  altitude: number | null;
  latitude_ref: string;
  longitude_ref: string;
}

export interface ExifMetadata {
  path: string;
  make: string | null;
  model: string | null;
  software: string | null;
  lens_model: string | null;
  exposure_time: string | null;
  f_number: string | null;
  iso: number | null;
  focal_length: string | null;
  flash: string | null;
  date_time_original: string | null;
  date_time_digitized: string | null;
  date_time: string | null;
  gps_timestamp: string | null;
  gps: ExifGpsCoordinates | null;
  width: number | null;
  height: number | null;
  orientation: number | null;
  color_space: string | null;
  image_unique_id: string | null;
  owner_name: string | null;
  serial_number: string | null;
  raw_tags: [string, string][];
}

/** Evidence file record used by the per-project .ffxdb database */
export interface ProjectDbEvidenceFile {
  id: string;
  path: string;
  filename: string;
  containerType: string;
  totalSize: number;
  segmentCount: number;
  discoveredAt: string;
  created?: string | null;
  modified?: string | null;
}

/** Project DB hash record */
export interface ProjectDbHashRecord {
  id: string;
  fileId: string;
  sourceId?: string | null;
  sourceRefJson?: string | null;
  algorithm: string;
  hashValue: string;
  computedAt: string;
  segmentIndex?: number | null;
  segmentName?: string | null;
  source: string;
}

/** Aggregated project DB hash facts by algorithm */
export interface DbHashAlgorithmSummary {
  algorithm: string;
  count: number;
  evidenceFileCount: number;
  sourceCount: number;
  latestComputedAt?: string | null;
}

/** Project DB hash verification record */
export interface ProjectDbVerificationRecord {
  id: string;
  hashId: string;
  verifiedAt: string;
  result: string;
  expectedHash: string;
  actualHash: string;
}

/** Project DB annotation record for offset- or line-based review findings */
export interface ProjectDbAnnotationRecord {
  id: string;
  filePath: string;
  containerPath?: string | null;
  annotationType: string;
  offsetStart?: number | null;
  offsetEnd?: number | null;
  lineStart?: number | null;
  lineEnd?: number | null;
  label: string;
  content?: string | null;
  color?: string | null;
  createdBy: string;
  createdAt: string;
  modifiedAt: string;
}

/** Project DB full-text search result across notes, bookmarks, annotations, artifacts, and analysis facts */
export interface ProjectDbFtsSearchResult {
  source: string;
  id: string;
  snippet: string;
  rank: number;
}

/** Aggregated hash verification facts by result status */
export interface DbVerificationResultSummary {
  result: string;
  count: number;
  hashCount: number;
  latestVerifiedAt?: string | null;
}

/** Request to compute a hash source and persist it to .ffxdb */
export interface ProjectDbHashSourceRequest {
  source: HashSourceInput;
  algorithm: HashAlgorithm | string;
  fileId?: string;
  evidenceFile?: ProjectDbEvidenceFile;
  hashRecordSource?: string;
}

/** Result from DB-aware source hashing */
export interface ProjectDbHashSourceResult {
  hashResult: HashSourceResult;
  hashRecord: ProjectDbHashRecord;
}

/** Bounded artifact extraction options */
export interface ArtifactExtractionOptions {
  headerBytes: number;
  previewBytes: number;
}

/** Stable evidence source reference emitted by backend artifact extraction */
export type EvidenceSourceRef =
  | { kind: "localFile"; path: string }
  | {
      kind: "containerEntry";
      containerPath: string;
      entryPath: string;
      containerType: string;
    }
  | {
      kind: "nestedContainerEntry";
      containerPath: string;
      nestedContainerPath: string;
      entryPath: string;
      containerType?: string;
    }
  | {
      kind: "vfsEntry";
      containerPath: string;
      entryPath: string;
      containerType?: string;
    };

/** Normalized artifact record shared by viewer/search/report engines */
export interface NormalizedArtifact {
  id: string;
  sourceRef: EvidenceSourceRef;
  sourceId: string;
  name: string;
  extension?: string;
  size: number;
  mimeType?: string;
  typeDescription: string;
  category: string;
  confidence: string;
  isText: boolean;
  contentPreview?: string;
  metadata: Record<string, string>;
}

/** Persisted normalized artifact record in .ffxdb */
export interface DbNormalizedArtifact {
  id: string;
  evidenceFileId?: string | null;
  sourceId: string;
  sourceRefJson: string;
  name: string;
  extension?: string | null;
  size: number;
  mimeType?: string | null;
  typeDescription: string;
  category: string;
  confidence: string;
  isText: boolean;
  contentPreview?: string | null;
  metadataJson?: string | null;
  extractedAt: string;
  extractor: string;
}

/** Aggregated normalized artifact facts by category */
export interface DbArtifactCategorySummary {
  category: string;
  count: number;
  totalSize: number;
  textCount: number;
  latestExtractedAt?: string | null;
}

/** Aggregated normalized artifact facts by evidence file */
export interface DbArtifactEvidenceSummary {
  evidenceFileId?: string | null;
  count: number;
  totalSize: number;
  textCount: number;
  categoryCount: number;
  latestExtractedAt?: string | null;
}

/** Aggregated normalized artifact facts by extractor engine */
export interface DbArtifactExtractorSummary {
  extractor: string;
  count: number;
  totalSize: number;
  textCount: number;
  categoryCount: number;
  evidenceFileCount: number;
  latestExtractedAt?: string | null;
}

/** Request to extract and persist a normalized artifact */
export interface ProjectDbExtractArtifactRequest {
  source: HashSourceInput;
  options?: ArtifactExtractionOptions | null;
  evidenceFileId?: string;
  evidenceFile?: ProjectDbEvidenceFile;
  extractor?: string;
}

/** Result from DB-aware artifact extraction */
export interface ProjectDbExtractArtifactResult {
  artifact: NormalizedArtifact;
  record: DbNormalizedArtifact;
}

/** Request to collect known OS identity artifacts from mixed evidence sources */
export interface ProjectDbCollectSystemIdentityRequest {
  sources: HashSourceInput[];
  options?: ArtifactExtractionOptions | null;
  evidenceFileId?: string;
  evidenceFile?: ProjectDbEvidenceFile;
  extractor?: string;
}

/** Per-source extraction failure from system identity collection */
export interface ProjectDbSystemIdentityCollectionError {
  sourceId: string;
  error: string;
}

/** Result from collecting known OS identity artifacts */
export interface ProjectDbCollectSystemIdentityResult {
  scanned: number;
  matched: number;
  inserted: number;
  skipped: number;
  records: DbNormalizedArtifact[];
  errors: ProjectDbSystemIdentityCollectionError[];
}

/** Request to collect known driver/module binary artifacts from mixed evidence sources */
export interface ProjectDbCollectBinaryArtifactsRequest {
  sources: HashSourceInput[];
  options?: ArtifactExtractionOptions | null;
  evidenceFileId?: string;
  evidenceFile?: ProjectDbEvidenceFile;
  extractor?: string;
}

/** Per-source extraction failure from driver/module binary collection */
export interface ProjectDbBinaryArtifactCollectionError {
  sourceId: string;
  error: string;
}

/** Result from collecting known driver/module binary artifacts */
export interface ProjectDbCollectBinaryArtifactsResult {
  scanned: number;
  matched: number;
  inserted: number;
  skipped: number;
  records: DbNormalizedArtifact[];
  errors: ProjectDbBinaryArtifactCollectionError[];
}

/** Bounded byte/source analysis options for hex and data review */
export interface SourceAnalysisOptions {
  offset?: number;
  length?: number;
  entropyWindowBytes?: number;
}

/** Binary source metadata used before choosing inline or ranged reads */
export interface ViewerBinaryInfo {
  path: string;
  size: number;
  maxInlineBytes: number;
  supportsRangeReads: boolean;
}

/** Ranged binary chunk returned as base64 for source-backed viewers */
export interface ViewerBinaryBase64Chunk {
  path: string;
  offset: number;
  bytesRead: number;
  totalSize: number;
  eof: boolean;
  data: string;
}

/** Ranged text chunk returned for source-backed viewers */
export interface ViewerTextChunk {
  path: string;
  offset: number;
  bytesRead: number;
  totalSize: number;
  eof: boolean;
  text: string;
}

/** Detected source signature */
export interface SourceSignature {
  offset: number;
  description: string;
  mimeType: string;
  extensions: string[];
  category: string;
  confidence: string;
  magicHex: string;
}

/** Entropy for one contiguous byte window */
export interface EntropyWindow {
  offset: number;
  length: number;
  entropy: number;
}

/** Text-like indicator extracted from analyzed source bytes */
export interface SourceIndicator {
  indicatorType: string;
  value: string;
  offset: number;
  length: number;
  confidence: string;
}

/** Source-aware byte analysis result for hex/data review engines */
export interface SourceAnalysis {
  sourceRef: EvidenceSourceRef;
  sourceId: string;
  totalSize: number;
  offset: number;
  bytesAnalyzed: number;
  magicHex: string;
  signatures: SourceSignature[];
  entropy: number;
  entropyWindows: EntropyWindow[];
  histogram: number[];
  printableBytes: number;
  nulBytes: number;
  highBitBytes: number;
  printableRatio: number;
  isLikelyText: boolean;
  indicators: SourceIndicator[];
  asciiPreview: string;
}

/** Persisted source-analysis record in .ffxdb */
export interface DbSourceAnalysisRecord {
  id: string;
  evidenceFileId?: string | null;
  sourceId: string;
  sourceRefJson: string;
  totalSize: number;
  offset: number;
  bytesAnalyzed: number;
  magicHex: string;
  signatureCount: number;
  primarySignature?: string | null;
  primaryMimeType?: string | null;
  primaryCategory?: string | null;
  entropy: number;
  printableRatio: number;
  isLikelyText: boolean;
  asciiPreview?: string | null;
  signaturesJson?: string | null;
  entropyWindowsJson?: string | null;
  histogramJson?: string | null;
  indicatorsJson?: string | null;
  analyzedAt: string;
  analyzer: string;
}

/** Aggregated persisted source-analysis facts by primary category */
export interface DbSourceAnalysisCategorySummary {
  category: string;
  count: number;
  evidenceFileCount: number;
  avgEntropy: number;
  textLikeCount: number;
  latestAnalyzedAt?: string | null;
}

/** Request to analyze and persist source byte facts */
export interface ProjectDbAnalyzeSourceRequest {
  source: HashSourceInput;
  options?: SourceAnalysisOptions | null;
  evidenceFileId?: string;
  evidenceFile?: ProjectDbEvidenceFile;
  analyzer?: string;
}

/** Result from DB-aware source analysis */
export interface ProjectDbAnalyzeSourceResult {
  analysis: SourceAnalysis;
  record: DbSourceAnalysisRecord;
}

/** Recovery operation interface */
export interface RecoveryOperation {
  id: string;
  operation_type: OperationType;
  state: RecoveryState;
  progress: number;
  created_at: string;
  updated_at: string;
  error_message?: string;
  metadata?: Record<string, unknown>;
}

/** Recovery stats interface */
export interface RecoveryStats {
  total: number;
  pending: number;
  in_progress: number;
  completed: number;
  failed: number;
}

/** File record for database */
export interface FileRecord {
  path: string;
  name: string;
  size: number;
  modified?: string;
  created?: string;
  file_type?: string;
}

/** Hash record for database */
export interface HashRecord {
  file_path: string;
  algorithm: HashAlgorithm;
  hash_value: string;
  computed_at: string;
}

/** Verification record for database */
export interface VerificationRecord {
  file_path: string;
  algorithm: HashAlgorithm;
  expected_hash: string;
  actual_hash: string;
  verified_at: string;
  is_match: boolean;
}

/** Extraction item */
export interface ExtractionItem {
  source_path: string;
  entry_path: string;
  destination_path: string;
}

/** Health check result */
export interface HealthStatus {
  status: "healthy" | "degraded" | "unhealthy";
  uptime_seconds: number;
  version: string;
  platform: string;
  memory_used_mb: number;
}
