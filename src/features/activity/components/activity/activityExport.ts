// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { ActivityLogEntry } from "@/types/project";
import { timelineCsvCell } from "@/features/timeline/timelineExport";

/** Convert activity entries to CSV string */
export const activitiesToCsv = (entries: ActivityLogEntry[]): string => {
  const header = "Timestamp,Category,Action,Description,User,File Path";
  const rows = entries.map(e => [
    e.timestamp, e.category, e.action, e.description, e.user, e.file_path,
  ].map(timelineCsvCell).join(","));
  return [header, ...rows].join("\n");
};

/** Convert activity entries to JSON string */
export const activitiesToJson = (entries: ActivityLogEntry[]): string => {
  return JSON.stringify(entries, null, 2);
};
