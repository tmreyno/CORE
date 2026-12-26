import type { ProjectReportRecord } from "../types/project";
import type { DbReportRecord } from "../types/projectDb";

/** Use the same report identity for publication and history acknowledgment. */
export function reportHistoryRow(report: ProjectReportRecord): DbReportRecord {
  return {
    id: report.id,
    title: report.title,
    reportType: report.report_type,
    format: report.format,
    outputPath: report.output_path,
    generatedAt: report.generated_at,
    generatedBy: report.generated_by,
    status: report.status,
    error: report.error,
    config: report.config?.projectOnly
      ? JSON.stringify({ projectOnly: true })
      : report.config ? JSON.stringify(report.config) : undefined,
  };
}
