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
  TimelineEvent,
} from "../../types";
import { ad1AcquisitionWarnings } from "../../../../utils/ad1References";
import type { EvidenceState } from "../hooks/useEvidenceState";
import type { EvidenceGroup } from "../types";
import type { ContainerInfo } from "../../../../types";
import type { FileHashInfo } from "../../../../types/hash";
import { getPreference } from "../../../preferences";
import {
  buildProjectDbEvidenceAppendices,
  type ProjectDbReportEvidence,
} from "../../../../report/api";
import { acquisitionReferences, reportDigest } from "./reportHash";
import { reportGroupStatus, reportSources, currentReportHash, hasFullEvidenceSelection, hasOnlyStoredSize, reportEvidenceType, getSegmentLabel, getDisplaySize } from "./evidenceUtils";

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
  evidenceAnnotations?: EvidenceState["evidenceAnnotations"];
  selectedEvidence: Accessor<Set<string>>;
  examinerSignature: Accessor<string>;
  examinerSignedDate: Accessor<string>;
  supervisorName: Accessor<string>;
  supervisorSignature: Accessor<string>;
  supervisorSignedDate: Accessor<string>;
  digitalSignatureConfirmed: Accessor<boolean>;
  approvalNotes: Accessor<string>;
  fileInfoMap: Map<string, ContainerInfo>;
  unavailable?: readonly string[];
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
  const sourceFor = reportSources(groups);
  const offline = new Set(params.unavailable);
  const records: ForensicReport["hash_records"] = [];

  for (const group of groups) {
    if (!selected.has(group.primaryFile.path)) continue;

    const info = fileInfoMap.get(group.primaryFile.path);
    const status = reportGroupStatus(group, params.fileStatusMap, offline);
    const annotation = params.evidenceAnnotations?.().get(group.primaryFile.path);
    const evidenceId = sourceFor(group.primaryFile.path)!;
    // A previous successful read may still be cached when a segment goes missing.
    const result = fileHashMap.get(group.primaryFile.path);
    const hashInfo = currentReportHash(result, info, status);
    const digest = includeHashes && hashInfo
      ? reportDigest(hashInfo, evidenceId, group.primaryFile.path, includeTimestamps) : undefined;
    if (digest) records.push(digest.record);
    const ewfInfo = info?.e01 || info?.l01;
    const ad1Info = info?.ad1;
    const references = acquisitionReferences(
      // A completed mismatch has a current digest. Preserve all references
      // so the examiner can see conflicts even when the row shows an error.
      includeHashes && (status?.status !== "error" || digest) ? ewfInfo?.stored_hashes ?? [] : [],
      digest?.acquisition ?? [], evidenceId, group.primaryFile.path,
    );
    // AD1 total_size sums only the parts on disk, so a partial sum cannot represent capacity.
    const capacity = info?.ad1?.missing_segments?.length || hasOnlyStoredSize(group, info)
      ? undefined : getDisplaySize(group, info);
    const notes = [
      `Source: ${group.primaryFile.path}`,
      annotation?.notes && `Examiner notes: ${annotation.notes}`,
      includeMetadata && ewfInfo?.case_number && `Container case number: ${ewfInfo.case_number}`,
      includeMetadata && ewfInfo?.examiner_name && `Acquisition examiner: ${ewfInfo.examiner_name}`,
      includeMetadata && ewfInfo?.evidence_number && `Container evidence number: ${ewfInfo.evidence_number}`,
      includeMetadata && ewfInfo?.description && `Container description: ${ewfInfo.description}`,
      digest && hashInfo?.comparisonSource === "history" && (
        hashInfo.verified === true ? "Matches prior computation only. Acquisition not verified"
          : hashInfo.verified === false ? "Does not match prior computation" : "Historical reference only"
      ),
      getSegmentLabel(group, info),
      references.invalid > 0 && `Invalid or unsupported EWF hash references omitted: ${references.invalid}`,
      references.conflict && "Conflicting stored references for the same algorithm. Review the source",
      ...ad1AcquisitionWarnings(info?.ad1).map(warning => warning.replace(/\.$/, "")),
      info?.ad1 && includeHashes && hashInfo
        ? /^(?:md5|sha-?1)$/i.test(hashInfo.algorithm)
          ? "AD1 acquisition verification uses FTK logical image hashes. Verify embedded files separately."
          : "AD1 physical segment checksum. Verify embedded files separately."
        : undefined,
      info?.ad1?.missing_segments?.length ? `Missing segments: ${info.ad1.missing_segments.join(", ")}` : undefined,
      status?.status === "error"
        ? `Evidence warning — ${status.error || "Read failed"}`
        : includeHashes && result?.fromProjectCache
          ? "Saved hash excluded. Current segments have not been rechecked"
          : includeHashes && !hashInfo ? "No computed hash available" : undefined,
    ].filter(Boolean);

    evidenceItems.push({
      evidence_id: evidenceId,
      description: group.primaryFile.filename,
      evidence_type: annotation?.type ?? reportEvidenceType(group.primaryFile, info),
      model: includeMetadata ? (ewfInfo?.model ?? undefined) : undefined,
      serial_number: includeMetadata ? (ewfInfo?.serial_number ?? undefined) : undefined,
      capacity: includeMetadata && capacity ? String(capacity) : undefined,
      // Only include timestamps if preference enabled
      acquisition_date: includeTimestamps
        ? (ewfInfo?.acquiry_date ?? ad1Info?.companion_log?.acquisition_date ?? undefined)
        : undefined,
      acquisition_hashes: references.hashes,
      verification_hashes: digest ? [digest.verification] : [],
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
    evidenceItems.every(item => item.verification_hashes.length > 0);
  const appendices = database
    ? buildProjectDbEvidenceAppendices(includeHashHistory ? database : {
        ...database, hashRecords: [], hashAlgorithmSummaries: [], verificationResultSummaries: [],
      })
    : [];

  const included = new Set(evidenceItems.map(item => item.evidence_id));
  const allSources = new Set(groups.map(group => sourceFor(group.primaryFile.path)));
  const partial = groups.length && !hasFullEvidenceSelection(groups, selected);
  const scopedFindings = findings().flatMap(finding => {
    const paths = finding.artifact_paths.map(sourceFor);
    const refs = new Set(finding.evidence_refs);
    for (const id of paths) if (id) refs.add(id);
    // An annotated artifact from a deselected source must not be silently
    // reattributed to the next selected item, including on a report revision.
    if ([...refs].some(id => allSources.has(id) && !included.has(id))) return [];
    if (partial && paths.some((id, index) => !id && (
      /^finding-(bm|note)-/.test(finding.id) || finding.artifact_paths[index].includes("::")
    ))) return [];
    return [{ ...finding, evidence_refs: [...refs] }];
  });

  return {
    metadata: metadata(),
    case_info: caseInfo(),
    examiner: examiner(),
    executive_summary: executiveSummary() || undefined,
    scope: scope() || undefined,
    methodology: methodology() || undefined,
    evidence_items: evidenceItems,
    chain_of_custody: chainOfCustody().map(record => record.source_path
      ? { ...record, evidence_id: sourceFor(record.source_path) } : record),
    findings: scopedFindings,
    timeline: projectTimeline ? projectTimeline() : [],
    hash_records: records,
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
