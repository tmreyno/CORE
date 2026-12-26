// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { ContainerInfo, DiscoveredFile } from "@/types";
import type { StoredHashInput, ContainerInfoInput, EvidenceItem, ProjectDbReportEvidence } from "./contracts";
import { invoke } from "@/infrastructure/tauri/invoke";
import { isTauri } from "@/utils/platform";

// =============================================================================
// Conversion Helpers
// =============================================================================

/**
 * Convert frontend container info to backend input format
 */
export function containerToInput(
  file: DiscoveredFile,
  info: ContainerInfo | undefined,
  hashInfo:
    { algorithm: string; hash: string; verified?: boolean | null } | undefined,
): ContainerInfoInput {
  // Extract data from various container types
  const ewfInfo = info?.e01 || info?.l01;
  const ad1Info = info?.ad1;
  const ufedInfo = info?.ufed;

  // Get stored hashes from container
  const storedHashes: StoredHashInput[] = [];

  if (ewfInfo?.stored_hashes) {
    for (const h of ewfInfo.stored_hashes) {
      storedHashes.push({
        algorithm: h.algorithm,
        hash: h.hash,
        verified: h.verified ?? undefined,
      });
    }
  }

  if (ad1Info?.companion_log) {
    const log = ad1Info.companion_log;
    if (log.md5_hash) {
      storedHashes.push({ algorithm: "MD5", hash: log.md5_hash });
    }
    if (log.sha1_hash) {
      storedHashes.push({ algorithm: "SHA1", hash: log.sha1_hash });
    }
  }

  return {
    container_type: file.container_type,
    path: file.path,
    filename: file.filename,
    size: file.size,
    case_number:
      ewfInfo?.case_number ??
      ad1Info?.companion_log?.case_number ??
      ufedInfo?.case_info?.case_identifier ??
      undefined,
    evidence_number:
      ewfInfo?.evidence_number ??
      ad1Info?.companion_log?.evidence_number ??
      ufedInfo?.evidence_number ??
      undefined,
    examiner_name:
      ewfInfo?.examiner_name ??
      ad1Info?.companion_log?.examiner ??
      ufedInfo?.case_info?.examiner_name ??
      undefined,
    description: ewfInfo?.description ?? undefined,
    notes: ewfInfo?.notes ?? ad1Info?.companion_log?.notes ?? undefined,
    acquiry_date:
      ewfInfo?.acquiry_date ??
      ad1Info?.companion_log?.acquisition_date ??
      ufedInfo?.extraction_info?.start_time ??
      undefined,
    model: ewfInfo?.model ?? ufedInfo?.device_info?.model ?? undefined,
    serial_number:
      ewfInfo?.serial_number ??
      ufedInfo?.device_info?.serial_number ??
      undefined,
    total_size:
      ewfInfo?.total_size ?? ad1Info?.total_size ?? ufedInfo?.size ?? undefined,
    stored_hashes: storedHashes.length > 0 ? storedHashes : undefined,
    computed_hash: hashInfo
      ? {
          algorithm: hashInfo.algorithm,
          hash: hashInfo.hash,
          verified: hashInfo.verified ?? undefined,
        }
      : undefined,
  };
}

/**
 * Convert multiple containers to input format
 */
export function containersToInputs(
  files: DiscoveredFile[],
  fileInfoMap: Map<string, ContainerInfo>,
  fileHashMap: Map<
    string,
    { algorithm: string; hash: string; verified?: boolean | null }
  >,
): ContainerInfoInput[] {
  return files.map((file) =>
    containerToInput(
      file,
      fileInfoMap.get(file.path),
      fileHashMap.get(file.path),
    ),
  );
}

// =============================================================================
// API Commands
// =============================================================================

/**
 * Extract evidence items from container info
 *
 * This sends container data to the backend for conversion to properly
 * formatted evidence items suitable for reports.
 */
export async function extractEvidenceFromContainers(
  containers: ContainerInfoInput[],
): Promise<EvidenceItem[]> {
  if (!isTauri) {
    void containers;
    return [];
  }

  return invoke<EvidenceItem[]>("extract_evidence_from_containers", {
    containers,
  });
}

/**
 * Extract report-ready evidence, hashes, and normalized artifacts from .ffxdb.
 */
export async function extractReportEvidenceFromProjectDb(): Promise<ProjectDbReportEvidence> {
  if (!isTauri) {
    return emptyProjectDbReportEvidence();
  }

  return invoke<ProjectDbReportEvidence>(
    "extract_report_evidence_from_project_db",
  );
}

function emptyProjectDbReportEvidence(): ProjectDbReportEvidence {
  return {
    evidenceItems: [],
    hashRecords: [],
    hashAlgorithmSummaries: [],
    verificationResultSummaries: [],
    artifacts: [],
    artifactSummaries: [],
    artifactCategories: [],
    artifactEvidenceSummaries: [],
    artifactExtractorSummaries: [],
    sourceAnalyses: [],
    sourceAnalysisSummaries: [],
    sourceAnalysisCategorySummaries: [],
    annotations: [],
  };
}
/**
 * Create a single evidence item from container info
 */
export async function createEvidenceFromContainer(
  container: ContainerInfoInput,
  evidenceId: string,
): Promise<EvidenceItem> {
  if (!isTauri) {
    void container;
    void evidenceId;
    throw new Error("Report evidence extraction is available in the desktop app.");
  }

  return invoke<EvidenceItem>("create_evidence_from_container", {
    container,
    evidenceId,
  });
}

/**
 * Generate evidence items from current app state
 *
 * Convenience function that converts file data and calls the backend.
 */
export async function generateEvidenceFromFiles(
  files: DiscoveredFile[],
  fileInfoMap: Map<string, ContainerInfo>,
  fileHashMap: Map<
    string,
    { algorithm: string; hash: string; verified?: boolean | null }
  >,
): Promise<EvidenceItem[]> {
  const containers = containersToInputs(files, fileInfoMap, fileHashMap);
  return extractEvidenceFromContainers(containers);
}
