// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

export * from "@core-suite/types/quick-export-report";

import type {
  EvidenceItem as BaseEvidenceItem, HashRecord as BaseHashRecord,
  QuickExportReport as BaseReport, CaseInfo,
} from "@core-suite/types/quick-export-report";

export interface EvidenceItem extends BaseEvidenceItem {
  sourceCase?: CaseInfo;
  warning?: string;
}
export interface HashRecord extends BaseHashRecord {
  sourceFilename?: string;
  comparisonSource?: "stored" | "history";
  comparedAgainst?: string;
}
export interface QuickExportReport extends BaseReport {
  evidence: EvidenceItem[];
  hashes: HashRecord[];
}
