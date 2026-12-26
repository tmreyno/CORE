// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { DbNormalizedArtifact, DbSourceAnalysisRecord, ProjectDbAnnotationRecord } from "@/api/commands";

export interface ProjectDbReportAppendix {
  appendix_id: string;
  title: string;
  content_type: "Markdown";
  content: string;
}

// =============================================================================
// Input Types (sent to backend)
// =============================================================================

export interface StoredHashInput {
  algorithm: string;
  hash: string;
  verified?: boolean;
}

export interface ContainerInfoInput {
  container_type: string;
  path: string;
  filename: string;
  size: number;
  // EWF fields
  case_number?: string;
  evidence_number?: string;
  examiner_name?: string;
  description?: string;
  notes?: string;
  acquiry_date?: string;
  model?: string;
  serial_number?: string;
  total_size?: number;
  // Hash info
  stored_hashes?: StoredHashInput[];
  computed_hash?: StoredHashInput;
}

// =============================================================================
// Output Types (received from backend)
// =============================================================================

export interface HashRecord {
  item: string;
  algorithm: string;
  value: string;
  computed_at?: string;
  verified?: boolean;
  source_id?: string;
  source_ref?: unknown;
}

export interface ImageInfo {
  format: string;
  file_names: string[];
  total_size: number;
  segments?: number;
  compression?: string;
  acquisition_tool?: string;
  acquisition_date?: string;
}

export interface EvidenceItem {
  evidence_id: string;
  description: string;
  evidence_type: string;
  make?: string;
  model?: string;
  serial_number?: string;
  capacity?: string;
  condition?: string;
  received_date?: string;
  submitted_by?: string;
  acquisition_hashes: HashRecord[];
  verification_hashes?: HashRecord[];
  image_info?: ImageInfo;
  notes?: string;
}

export interface ProjectDbReportEvidence {
  evidenceItems: EvidenceItem[];
  hashRecords: HashRecord[];
  hashAlgorithmSummaries: ReportHashAlgorithmSummary[];
  verificationResultSummaries: ReportVerificationResultSummary[];
  artifacts: DbNormalizedArtifact[];
  systemIdentityArtifacts?: DbNormalizedArtifact[];
  artifactSummaries: ReportArtifactSummary[];
  artifactCategories: ReportArtifactCategorySummary[];
  artifactEvidenceSummaries: ReportArtifactEvidenceSummary[];
  artifactExtractorSummaries: ReportArtifactExtractorSummary[];
  sourceAnalyses: DbSourceAnalysisRecord[];
  sourceAnalysisSummaries: ReportSourceAnalysisSummary[];
  sourceAnalysisCategorySummaries: ReportSourceAnalysisCategorySummary[];
  annotations: ProjectDbAnnotationRecord[];
}

export interface ReportHashAlgorithmSummary {
  algorithm: string;
  algorithmLabel: string;
  count: number;
  evidenceFileCount: number;
  sourceCount: number;
  latestComputedAt?: string | null;
}

export interface ReportVerificationResultSummary {
  result: string;
  count: number;
  hashCount: number;
  latestVerifiedAt?: string | null;
}

export interface ReportArtifactSummary {
  id: string;
  evidenceFileId?: string | null;
  sourceId: string;
  sourceRef?: unknown | null;
  name: string;
  category: string;
  typeDescription: string;
  mimeType?: string | null;
  size: number;
  sizeDisplay: string;
  confidence: string;
  isText: boolean;
  preview?: string | null;
  metadata: Record<string, string>;
  extractor: string;
  extractedAt: string;
}

export interface ReportArtifactCategorySummary {
  category: string;
  count: number;
}

export interface ReportArtifactEvidenceSummary {
  evidenceFileId?: string | null;
  count: number;
  totalSize: number;
  totalSizeDisplay: string;
  textCount: number;
  categoryCount: number;
  latestExtractedAt?: string | null;
}

export interface ReportArtifactExtractorSummary {
  extractor: string;
  count: number;
  totalSize: number;
  totalSizeDisplay: string;
  textCount: number;
  categoryCount: number;
  evidenceFileCount: number;
  latestExtractedAt?: string | null;
}

export interface ReportSourceAnalysisSummary {
  id: string;
  evidenceFileId?: string | null;
  sourceId: string;
  sourceRef?: unknown | null;
  totalSize: number;
  totalSizeDisplay: string;
  offset: number;
  bytesAnalyzed: number;
  bytesAnalyzedDisplay: string;
  magicHex: string;
  signatureCount: number;
  primarySignature?: string | null;
  primaryMimeType?: string | null;
  primaryCategory: string;
  entropy: number;
  printableRatio: number;
  isLikelyText: boolean;
  indicators: ReportSourceIndicator[];
  indicatorCount: number;
  preview?: string | null;
  analyzedAt: string;
  analyzer: string;
}

export interface ReportSourceIndicator {
  indicatorType: string;
  value: string;
  offset: number;
  length: number;
  confidence: string;
}

export interface ReportSourceAnalysisCategorySummary {
  category: string;
  count: number;
  evidenceFileCount: number;
  avgEntropy: number;
  textLikeCount: number;
  latestAnalyzedAt?: string | null;
}
