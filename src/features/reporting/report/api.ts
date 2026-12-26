// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { invoke } from "@/infrastructure/tauri/invoke";
import { isTauri } from "@/utils/platform";

export type * from "./contracts";
export * from "./assistant";
export * from "./evidence";
export * from "./appendices";

/**
 * Get a report template for a specific investigation type
 */
export async function getReportTemplate(
  investigationType: string,
): Promise<unknown> {
  if (!isTauri) {
    void investigationType;
    return null;
  }

  return invoke("get_report_template", { investigationType });
}

/**
 * Export report to JSON
 */
export async function exportReportJson(report: unknown): Promise<string> {
  if (!isTauri) {
    return JSON.stringify(report, null, 2);
  }

  return invoke<string>("export_report_json", { report });
}

/**
 * Import report from JSON
 */
export async function importReportJson(json: string): Promise<unknown> {
  if (!isTauri) {
    return JSON.parse(json);
  }

  return invoke("import_report_json", { json });
}
