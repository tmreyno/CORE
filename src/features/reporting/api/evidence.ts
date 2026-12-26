// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { ContainerInfo, DiscoveredFile } from "@/types";
import type { FileHashInfo } from "@/types/hash";
import { sourceHashes, storedReferences, verifiedComparison } from "./generator";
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
  hashInfo: FileHashInfo | undefined,
): ContainerInfoInput {
  // Extract data from various container types
  const ewfInfo = info?.e01 || info?.l01;
  const ad1Info = info?.ad1;
  const ufedInfo = info?.ufed;

  // The lightweight native schema accepts only container-level references.
  // Preserve the original reference separately from the current comparison.
  const storedHashes: StoredHashInput[] = storedReferences(info)
    .filter(hash => !hash.filename)
    .map(({ algorithm, hash }) => ({ algorithm, hash }));
  const computed = sourceHashes(file, info, hashInfo).find(hash => hash.computedHash);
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
    computed_hash: computed && hashInfo ? {
      algorithm: hashInfo.algorithm, hash: hashInfo.hash, verified: computed.verified ?? undefined,
    } : undefined,
  };
}

/**
 * Convert multiple containers to input format
 */
export function containersToInputs(
  files: DiscoveredFile[],
  fileInfoMap: Map<string, ContainerInfo>,
  fileHashMap: Map<string, FileHashInfo>,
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

// Callers can supply raw container inputs without using containerToInput.
function checkedContainer(input: ContainerInfoInput): ContainerInfoInput {
  const stored = input.stored_hashes?.map(({ algorithm, hash }) => ({ algorithm, hash }));
  const computed = input.computed_hash;
  const key = (name: string) => name.toUpperCase().replace("-", "");
  const references = stored?.filter(h => computed && key(h.algorithm) === key(computed.algorithm)) ?? [];
  return {
    ...input, stored_hashes: stored,
    computed_hash: computed && {
      ...computed, verified: verifiedComparison(computed, references.map(h => h.hash)) ?? undefined,
    },
  };
}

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
    containers: containers.map(checkedContainer),
  });
}

/**
 * Extract report-ready evidence, hashes, and normalized artifacts from .ffxdb.
 */
export async function extractReportEvidenceFromProjectDb(
  reportScope?: import("@/features/projects/api/useProjectDbSync").ReportProjectScope,
): Promise<ProjectDbReportEvidence> {
  if (!isTauri) {
    return emptyProjectDbReportEvidence();
  }

  return invoke<ProjectDbReportEvidence>(
    "extract_report_evidence_from_project_db", { reportScope },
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
    container: checkedContainer(container),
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
  fileHashMap: Map<string, FileHashInfo>,
): Promise<EvidenceItem[]> {
  const containers = containersToInputs(files, fileInfoMap, fileHashMap);
  return extractEvidenceFromContainers(containers);
}
