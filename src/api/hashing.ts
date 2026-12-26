// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { invoke } from "@/infrastructure/tauri/invoke";
import type { HashAlgorithm, HashSourceInput, HashSourceResult, ProjectDbHashRecord, DbHashAlgorithmSummary, ProjectDbVerificationRecord, DbVerificationResultSummary, ProjectDbHashSourceRequest, ProjectDbHashSourceResult } from "./contracts";

// =============================================================================
// Hash Commands
// =============================================================================

export const hashCommands = {
  /**
   * Hash a local file or container entry through the shared byte-source engine.
   */
  computeSource: (
    source: HashSourceInput,
    algorithm: HashAlgorithm | string,
  ): Promise<HashSourceResult> =>
    invoke<HashSourceResult>("hash_source", { source, algorithm }),

  /**
   * Hash a local file or container entry and persist the immutable hash record
   * to the active project database.
   */
  computeSourceAndInsert: (
    request: ProjectDbHashSourceRequest,
  ): Promise<ProjectDbHashSourceResult> =>
    invoke<ProjectDbHashSourceResult>("project_db_hash_source_and_insert", {
      request,
    }),

  /**
   * Summarize stored project DB hashes by algorithm.
   */
  summarizeByAlgorithm: (): Promise<DbHashAlgorithmSummary[]> =>
    invoke<DbHashAlgorithmSummary[]>(
      "project_db_summarize_hashes_by_algorithm",
    ),

  /**
   * Read all stored hashes for an evidence file.
   */
  getForFile: (fileId: string): Promise<ProjectDbHashRecord[]> =>
    invoke<ProjectDbHashRecord[]>("project_db_get_hashes_for_file", { fileId }),

  /**
   * Read all stored hashes for a source-aware byte target.
   */
  getForSource: (sourceId: string): Promise<ProjectDbHashRecord[]> =>
    invoke<ProjectDbHashRecord[]>("project_db_get_hashes_for_source", {
      sourceId,
    }),

  /**
   * Read the latest stored hash for a source-aware byte target and algorithm.
   */
  getLatestForSource: (
    sourceId: string,
    algorithm: HashAlgorithm | string,
  ): Promise<ProjectDbHashRecord | null> =>
    invoke<ProjectDbHashRecord | null>(
      "project_db_get_latest_hash_for_source",
      {
        sourceId,
        algorithm,
      },
    ),

  /**
   * Insert a hash verification record in the active project DB.
   */
  insertVerification: (
    verification: ProjectDbVerificationRecord,
  ): Promise<void> =>
    invoke("project_db_insert_verification", { v: verification }),

  /**
   * Read verification records for a stored hash.
   */
  getVerificationsForHash: (
    hashId: string,
  ): Promise<ProjectDbVerificationRecord[]> =>
    invoke<ProjectDbVerificationRecord[]>(
      "project_db_get_verifications_for_hash",
      {
        hashId,
      },
    ),

  /**
   * Summarize stored hash verifications by result status.
   */
  summarizeVerificationsByResult: (): Promise<DbVerificationResultSummary[]> =>
    invoke<DbVerificationResultSummary[]>(
      "project_db_summarize_verifications_by_result",
    ),

  /**
   * Queue operations
   */
  queue: {
    resume: (): Promise<void> => invoke("hash_queue_resume"),
    pause: (): Promise<void> => invoke("hash_queue_pause"),
    clearCompleted: (): Promise<void> => invoke("hash_queue_clear_completed"),
  },
};
