// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { invoke } from "@/infrastructure/tauri/invoke";
import { isTauri } from "@/utils/platform";

// =============================================================================
// Types (match Rust merge module)
// =============================================================================

export interface ProjectMergeSummary {
  cffxPath: string;
  ffxdbPath: string;
  ffxdbExists: boolean;
  name: string;
  projectId: string;
  /** Owner/Examiner name from project owner_name field */
  ownerName: string | null;
  createdAt: string;
  savedAt: string;
  evidenceFileCount: number;
  hashCount: number;
  artifactCount: number;
  sourceAnalysisCount: number;
  sessionCount: number;
  activityCount: number;
  bookmarkCount: number;
  noteCount: number;
  tabCount: number;
  reportCount: number;
  rootPath: string;
  /** Examiners/users found in .cffx and .ffxdb */
  examiners: MergeExaminerInfo[];
  /** Evidence collection summaries from .ffxdb */
  collections: MergeCollectionSummary[];
  /** COC item summaries from .ffxdb */
  cocItems: MergeCocSummary[];
  /** Form submission summaries from .ffxdb */
  formSubmissions: MergeFormSummary[];
  /** Evidence file summaries from .ffxdb */
  evidenceFiles: MergeEvidenceFileSummary[];
}

/** Examiner/user found in .cffx or .ffxdb */
export interface MergeExaminerInfo {
  name: string;
  displayName: string | null;
  /** Where this name was found: "cffx" or "ffxdb" */
  source: string;
  /** Role context: "project owner", "session user", "collecting officer", etc. */
  role: string;
}

/** Evidence collection summary from .ffxdb */
export interface MergeCollectionSummary {
  id: string;
  caseNumber: string;
  collectionDate: string;
  collectingOfficer: string;
  collectionLocation: string;
  status: string;
  itemCount: number;
}

/** COC item summary from .ffxdb */
export interface MergeCocSummary {
  id: string;
  cocNumber: string;
  caseNumber: string;
  evidenceId: string;
  description: string;
  submittedBy: string;
  receivedBy: string;
  status: string;
}

/** Form submission summary from .ffxdb */
export interface MergeFormSummary {
  id: string;
  templateId: string;
  caseNumber: string | null;
  status: string;
  createdAt: string;
  /** Collecting officer (from data_json for evidence_collection templates) */
  collectingOfficer: string | null;
  /** Collection location (from data_json for evidence_collection templates) */
  collectionLocation: string | null;
  /** Lead examiner (from data_json for IAR/activity templates) */
  leadExaminer: string | null;
}

/** Evidence file summary from .ffxdb */
export interface MergeEvidenceFileSummary {
  id: string;
  path: string;
  filename: string;
  containerType: string;
  totalSize: number;
}

/** Owner assignment for a source project during merge */
export interface MergeSourceAssignment {
  cffxPath: string;
  ownerName: string;
}

/** Exclusion configuration for selective merging.
 *
 * Allows users to skip entire data categories or individual items by ID.
 */
export interface MergeExclusions {
  /** Table category names to skip entirely.
   * Valid: "evidence", "bookmarks_notes", "activity", "reports", "tags",
   * "searches", "coc", "collections", "forms", "documents", "exports", "processed"
   */
  skipCategories?: string[];
  /** Individual evidence file IDs to exclude (also excludes their hashes/verifications) */
  excludeEvidenceFileIds?: string[];
  /** Individual COC item IDs to exclude (also excludes their amendments/audit/transfers) */
  excludeCocItemIds?: string[];
  /** Individual evidence collection IDs to exclude (also excludes their collected_items) */
  excludeCollectionIds?: string[];
  /** Individual form submission IDs to exclude */
  excludeFormSubmissionIds?: string[];
}

/** All supported merge data categories */
export type MergeDataCategory =
  | "evidence"
  | "bookmarks_notes"
  | "activity"
  | "reports"
  | "tags"
  | "searches"
  | "coc"
  | "collections"
  | "forms"
  | "documents"
  | "exports"
  | "processed";

/** Category metadata for display */
export interface MergeCategoryInfo {
  id: MergeDataCategory;
  label: string;
  description: string;
  /** Stat keys to sum from ProjectMergeSummary for this category */
  statKeys: (keyof ProjectMergeSummary)[];
}

/** Ordered list of all merge categories with display info */
export const MERGE_CATEGORIES: MergeCategoryInfo[] = [
  { id: "evidence", label: "Evidence & Engine Data", description: "Evidence containers, hashes, verifications, normalized artifacts, and source-analysis records", statKeys: ["evidenceFileCount", "hashCount", "artifactCount", "sourceAnalysisCount"] },
  { id: "bookmarks_notes", label: "Bookmarks & Notes", description: "Bookmarks, notes, and annotations", statKeys: ["bookmarkCount", "noteCount"] },
  { id: "activity", label: "Activity & Sessions", description: "User sessions, activity log, and user records", statKeys: ["sessionCount", "activityCount"] },
  { id: "coc", label: "Chain of Custody", description: "COC items, amendments, audit log, and transfers", statKeys: [] },
  { id: "collections", label: "Evidence Collections", description: "Evidence collection records and collected items", statKeys: [] },
  { id: "forms", label: "Form Submissions", description: "Schema-driven form submissions", statKeys: [] },
  { id: "reports", label: "Reports", description: "Generated reports", statKeys: ["reportCount"] },
  { id: "tags", label: "Tags", description: "Tags and tag assignments", statKeys: [] },
  { id: "searches", label: "Searches", description: "Saved and recent searches", statKeys: [] },
  { id: "documents", label: "Case Documents", description: "Case document records", statKeys: [] },
  { id: "exports", label: "Export History", description: "Export history records", statKeys: [] },
  { id: "processed", label: "Processed Databases", description: "AXIOM, Cellebrite, Autopsy case data", statKeys: [] },
];

/** Provenance record for a merged source project */
export interface MergeSource {
  sourceProjectId: string;
  sourceProjectName: string;
  sourceCffxPath: string;
  ownerName: string;
  mergedAt: string;
  evidenceFileCount: number;
  sessionCount: number;
  activityCount: number;
  bookmarkCount: number;
  noteCount: number;
}

export interface MergeStats {
  projectsMerged: number;
  usersMerged: number;
  sessionsMerged: number;
  activityEntriesMerged: number;
  evidenceFilesMerged: number;
  hashesMerged: number;
  artifactsMerged: number;
  sourceAnalysesMerged: number;
  bookmarksMerged: number;
  notesMerged: number;
  tabsMerged: number;
  reportsMerged: number;
  tagsMerged: number;
  searchesMerged: number;
  ffxdbTablesMerged: number;
}

export interface MergeResult {
  success: boolean;
  cffxPath: string | null;
  ffxdbPath: string | null;
  error: string | null;
  stats: MergeStats | null;
  /** Provenance records for each source project */
  sources: MergeSource[] | null;
}

// =============================================================================
// API Functions
// =============================================================================

/** Analyze multiple .cffx files and return summaries for the merge wizard. */
export async function analyzeProjects(
  cffxPaths: string[],
): Promise<ProjectMergeSummary[]> {
  if (!isTauri) {
    void cffxPaths;
    throw new Error("Project merge analysis is available in the desktop app.");
  }

  return invoke<ProjectMergeSummary[]>("project_merge_analyze", {
    cffxPaths,
  });
}

/** Execute a full project merge. */
export async function executeMerge(
  cffxPaths: string[],
  outputPath: string,
  mergedName: string,
  newRoot?: string,
  ownerAssignments?: MergeSourceAssignment[],
  exclusions?: MergeExclusions,
): Promise<MergeResult> {
  if (!isTauri) {
    void cffxPaths;
    void newRoot;
    void ownerAssignments;
    void exclusions;
    return {
      success: false,
      cffxPath: outputPath || null,
      ffxdbPath: null,
      error: "Project merge is available in the desktop app.",
      stats: null,
      sources: null,
    };
  }

  return invoke<MergeResult>("project_merge_execute", {
    cffxPaths,
    outputPath,
    mergedName,
    newRoot: newRoot ?? null,
    ownerAssignments: ownerAssignments ?? null,
    exclusions: exclusions ?? null,
  });
}
