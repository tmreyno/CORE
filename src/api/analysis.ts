// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { invoke } from "@/infrastructure/tauri/invoke";
import type { HashSourceInput, ArtifactExtractionOptions, NormalizedArtifact, DbNormalizedArtifact, DbArtifactCategorySummary, DbArtifactEvidenceSummary, DbArtifactExtractorSummary, ProjectDbExtractArtifactRequest, ProjectDbExtractArtifactResult, ProjectDbCollectSystemIdentityRequest, ProjectDbCollectSystemIdentityResult, ProjectDbCollectBinaryArtifactsRequest, ProjectDbCollectBinaryArtifactsResult, DbSourceAnalysisRecord, DbSourceAnalysisCategorySummary, ProjectDbAnalyzeSourceRequest, ProjectDbAnalyzeSourceResult } from "./contracts";

// =============================================================================
// Artifact Commands
// =============================================================================

export const artifactCommands = {
  /**
   * Extract a normalized artifact record from a local file or container entry.
   */
  extractSource: (
    source: HashSourceInput,
    options?: ArtifactExtractionOptions,
  ): Promise<NormalizedArtifact> =>
    invoke<NormalizedArtifact>("artifact_extract_source", { source, options }),

  /**
   * Insert or replace a normalized artifact record in the active project DB.
   */
  upsert: (artifact: DbNormalizedArtifact): Promise<void> =>
    invoke("project_db_upsert_artifact", { artifact }),

  /**
   * Read a normalized artifact record by ID.
   */
  get: (id: string): Promise<DbNormalizedArtifact | null> =>
    invoke<DbNormalizedArtifact | null>("project_db_get_artifact", { id }),

  /**
   * List normalized artifacts across the active project.
   */
  list: (limit?: number): Promise<DbNormalizedArtifact[]> =>
    invoke<DbNormalizedArtifact[]>("project_db_list_artifacts", { limit }),

  /**
   * List normalized artifacts for an evidence file.
   */
  listForEvidence: (evidenceFileId: string): Promise<DbNormalizedArtifact[]> =>
    invoke<DbNormalizedArtifact[]>("project_db_list_artifacts_for_evidence", {
      evidenceFileId,
    }),

  /**
   * List normalized artifacts by category.
   */
  listByCategory: (
    category: string,
    limit?: number,
  ): Promise<DbNormalizedArtifact[]> =>
    invoke<DbNormalizedArtifact[]>("project_db_list_artifacts_by_category", {
      category,
      limit,
    }),

  /**
   * Summarize normalized artifacts by category.
   */
  summarizeByCategory: (): Promise<DbArtifactCategorySummary[]> =>
    invoke<DbArtifactCategorySummary[]>(
      "project_db_summarize_artifacts_by_category",
    ),

  /**
   * Summarize normalized artifacts by evidence file.
   */
  summarizeByEvidence: (): Promise<DbArtifactEvidenceSummary[]> =>
    invoke<DbArtifactEvidenceSummary[]>(
      "project_db_summarize_artifacts_by_evidence",
    ),

  /**
   * Summarize normalized artifacts by extractor engine.
   */
  summarizeByExtractor: (): Promise<DbArtifactExtractorSummary[]> =>
    invoke<DbArtifactExtractorSummary[]>(
      "project_db_summarize_artifacts_by_extractor",
    ),

  /**
   * Extract a normalized artifact and persist it to the active project DB.
   */
  extractSourceAndInsert: (
    request: ProjectDbExtractArtifactRequest,
  ): Promise<ProjectDbExtractArtifactResult> =>
    invoke<ProjectDbExtractArtifactResult>(
      "project_db_extract_artifact_source",
      {
        request,
      },
    ),

  /**
   * Extract and persist known Windows/Linux/macOS system identity artifacts
   * from a batch of candidate evidence sources.
   */
  collectSystemIdentitySources: (
    request: ProjectDbCollectSystemIdentityRequest,
  ): Promise<ProjectDbCollectSystemIdentityResult> =>
    invoke<ProjectDbCollectSystemIdentityResult>(
      "project_db_collect_system_identity_sources",
      {
        request,
      },
    ),

  /**
   * Extract and persist known driver/module binary artifacts from a batch of
   * candidate evidence sources.
   */
  collectBinaryArtifactSources: (
    request: ProjectDbCollectBinaryArtifactsRequest,
  ): Promise<ProjectDbCollectBinaryArtifactsResult> =>
    invoke<ProjectDbCollectBinaryArtifactsResult>(
      "project_db_collect_binary_artifact_sources",
      {
        request,
      },
    ),
};

// =============================================================================
// Source Analysis Commands
// =============================================================================

export const sourceAnalysisCommands = {
  /**
   * Read a persisted source-analysis record by ID.
   */
  get: (id: string): Promise<DbSourceAnalysisRecord | null> =>
    invoke<DbSourceAnalysisRecord | null>("project_db_get_source_analysis", {
      id,
    }),

  /**
   * List persisted source-analysis records.
   */
  list: (limit?: number): Promise<DbSourceAnalysisRecord[]> =>
    invoke<DbSourceAnalysisRecord[]>("project_db_list_source_analyses", {
      limit,
    }),

  /**
   * Summarize persisted source analyses by primary signature category.
   */
  summarizeByCategory: (): Promise<DbSourceAnalysisCategorySummary[]> =>
    invoke<DbSourceAnalysisCategorySummary[]>(
      "project_db_summarize_source_analyses_by_category",
    ),

  /**
   * Analyze a local file or container entry and persist the source-analysis record.
   */
  analyzeSourceAndInsert: (
    request: ProjectDbAnalyzeSourceRequest,
  ): Promise<ProjectDbAnalyzeSourceResult> =>
    invoke<ProjectDbAnalyzeSourceResult>(
      "project_db_analyze_source_and_insert",
      {
        request,
      },
    ),
};
