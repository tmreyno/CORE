// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { Accessor } from "solid-js";
import type {
  ForensicReport,
  ReportMetadata,
  CaseInfo,
  ExaminerInfo,
  Finding,
  CustodyRecord,
  EvidenceItem,
  SignatureRecord,
  HashAlgorithmType,
  TimelineEvent,
} from "../../types";
import { ad1AcquisitionWarnings } from "../../../../utils/ad1References";
import type { EvidenceGroup } from "../types";
import type { ContainerInfo } from "../../../../types";
import type { FileHashInfo } from "../../../../types/hash";
import { getPreference } from "../../../preferences";
import {
  buildProjectDbEvidenceAppendices,
  type ProjectDbReportEvidence,
} from "../../../../report/api";
import { currentReportHash, hasFullEvidenceSelection, hasOnlyStoredSize, detectEvidenceType, getSegmentLabel, getDisplaySize } from "./evidenceUtils";

export interface ReportBuilderParams {
  metadata: Accessor<ReportMetadata>;
  caseInfo: Accessor<CaseInfo>;
  examiner: Accessor<ExaminerInfo>;
  executiveSummary: Accessor<string>;
  scope: Accessor<string>;
  methodology: Accessor<string>;
  conclusions: Accessor<string>;
  findings: Accessor<Finding[]>;
  chainOfCustody: Accessor<CustodyRecord[]>;
  groupedEvidence: Accessor<EvidenceGroup[]>;
  selectedEvidence: Accessor<Set<string>>;
  examinerSignature: Accessor<string>;
  examinerSignedDate: Accessor<string>;
  supervisorName: Accessor<string>;
  supervisorSignature: Accessor<string>;
  supervisorSignedDate: Accessor<string>;
  digitalSignatureConfirmed: Accessor<boolean>;
  approvalNotes: Accessor<string>;
  fileInfoMap: Map<string, ContainerInfo>;
  fileStatusMap?: ReadonlyMap<string, { status: string; error?: string }>;
  fileHashMap: Map<string, FileHashInfo>;
  /** Timeline events derived from project activity log */
  projectTimeline?: Accessor<TimelineEvent[]>;
  appendicesEnabled: boolean;
  /** Optional project DB engine evidence already loaded by the caller */
  projectDbEvidence?: Accessor<ProjectDbReportEvidence | null | undefined>;
}

export function buildForensicReport(params: ReportBuilderParams): ForensicReport {
  const {
    metadata,
    caseInfo,
    examiner,
    executiveSummary,
    scope,
    methodology,
    conclusions,
    findings,
    chainOfCustody,
    groupedEvidence,
    selectedEvidence,
    examinerSignature,
    examinerSignedDate,
    supervisorName,
    supervisorSignature,
    supervisorSignedDate,
    digitalSignatureConfirmed,
    approvalNotes,
    fileInfoMap,
    fileHashMap,
    projectTimeline,
    projectDbEvidence,
  } = params;

  // Get report preferences
  const includeHashes = getPreference("includeHashesInReports");
  const includeTimestamps = getPreference("includeTimestampsInReports");
  const includeMetadata = getPreference("includeMetadataInReports");

  // Build evidence items from selected files
  const evidenceItems: EvidenceItem[] = [];
  const groups = groupedEvidence();
  const selected = selectedEvidence();

  for (const group of groups) {
    if (!selected.has(group.primaryFile.path)) continue;

    const info = fileInfoMap.get(group.primaryFile.path);
    const status = params.fileStatusMap?.get(group.primaryFile.path);
    // A previous successful read may still be cached when a segment goes missing.
    const result = fileHashMap.get(group.primaryFile.path);
    const hashInfo = currentReportHash(result, info, status);
    // AD1 total_size sums only the parts on disk, so a partial sum cannot represent capacity.
    const capacity = info?.ad1?.missing_segments?.length || hasOnlyStoredSize(group, info)
      ? undefined : getDisplaySize(group, info);
    const notes = [
      getSegmentLabel(group, info),
      ...ad1AcquisitionWarnings(info?.ad1).map(warning => warning.replace(/\.$/, "")),
      info?.ad1 && includeHashes && hashInfo
        ? /^(?:md5|sha-?1)$/i.test(hashInfo.algorithm)
          ? "AD1 acquisition verification uses FTK logical image hashes. Verify embedded files separately."
          : "AD1 physical segment checksum. Verify embedded files separately."
        : undefined,
      info?.ad1?.missing_segments?.length ? `Missing segments: ${info.ad1.missing_segments.join(", ")}` : undefined,
      status?.status === "error" && status.error
        ? `Evidence warning — ${status.error}`
        : includeHashes && result?.fromProjectCache
          ? "Saved hash excluded. Current segments have not been rechecked"
          : includeHashes && !hashInfo ? "No computed hash available" : undefined,
    ].filter(Boolean);

    const ewfInfo = info?.e01 || info?.l01;
    const ad1Info = info?.ad1;

    evidenceItems.push({
      evidence_id: `EV${String(evidenceItems.length + 1).padStart(3, "0")}`,
      description: group.primaryFile.filename,
      evidence_type: detectEvidenceType(group.primaryFile, info),
      // Only include metadata if preference enabled
      make: includeMetadata ? undefined : undefined, // EWF format doesn't have manufacturer in current schema
      model: includeMetadata ? (ewfInfo?.model ?? undefined) : undefined,
      serial_number: includeMetadata ? (ewfInfo?.serial_number ?? undefined) : undefined,
      capacity: includeMetadata && capacity ? String(capacity) : undefined,
      // Only include timestamps if preference enabled
      acquisition_date: includeTimestamps
        ? (ewfInfo?.acquiry_date ?? ad1Info?.companion_log?.acquisition_date ?? undefined)
        : undefined,
      acquisition_method: includeMetadata ? (ewfInfo?.description ?? undefined) : undefined,
      acquisition_tool: undefined, // Not available in current EWF schema
      // Only include hashes if preference enabled
      acquisition_hashes:
        includeHashes && hashInfo
          ? [
              {
                item: group.primaryFile.filename,
                algorithm: hashInfo.algorithm as HashAlgorithmType,
                value: hashInfo.hash,
                verified: hashInfo.verified ?? undefined,
              },
            ]
          : [],
      verification_hashes: [],
      notes: notes.join(". ") || undefined,
    });
  }

  // Build signatures array
  const signatures: SignatureRecord[] = [];
  if (examinerSignature()) {
    signatures.push({
      role: "examiner",
      name: examiner().name,
      signature: examinerSignature(),
      signed_date: examinerSignedDate() || undefined,
      certified: digitalSignatureConfirmed(),
    });
  }
  if (supervisorName() || supervisorSignature()) {
    signatures.push({
      role: "supervisor",
      name: supervisorName(),
      signature: supervisorSignature() || undefined,
      signed_date: supervisorSignedDate() || undefined,
      notes: approvalNotes() || undefined,
    });
  }

  // These database summaries aggregate all sources, so individual rows cannot
  // be safely attributed to a partial evidence selection.
  const database = params.appendicesEnabled && hasFullEvidenceSelection(groups, selected)
    ? projectDbEvidence?.()
    : undefined;
  // Avoid reintroducing excluded or cached hashes through historical tables.
  const includeHashHistory = includeHashes &&
    evidenceItems.every(item => item.acquisition_hashes.length > 0);
  const appendices = database
    ? buildProjectDbEvidenceAppendices(includeHashHistory ? database : {
        ...database, hashRecords: [], hashAlgorithmSummaries: [], verificationResultSummaries: [],
      })
    : [];

  return {
    metadata: metadata(),
    case_info: caseInfo(),
    examiner: examiner(),
    executive_summary: executiveSummary() || undefined,
    scope: scope() || undefined,
    methodology: methodology() || undefined,
    evidence_items: evidenceItems,
    chain_of_custody: chainOfCustody(),
    findings: findings(),
    timeline: projectTimeline ? projectTimeline() : [],
    hash_records: evidenceItems.flatMap(item =>
      item.acquisition_hashes.map(hash => ({
        item_reference: item.description,
        algorithm: hash.algorithm,
        value: hash.value,
        verified: hash.verified,
      })),
    ),
    tools: [
      {
        name: "CORE-FFX",
        version: typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : "unknown",
        vendor: "FFX Team",
        purpose: "Forensic image analysis and report generation",
      },
    ],
    conclusions: conclusions() || undefined,
    appendices,
    signatures: signatures.length > 0 ? signatures : undefined,
    notes: undefined,
  };
}
