import type { ReportProjectScope } from "@/features/projects/api/useProjectDbSync";
import type { DbReportRecord } from "@/types/projectDb";
import { invoke } from "@/infrastructure/tauri/invoke";

type ReportDestination = {
  outputPath: string;
  reportScope?: ReportProjectScope;
  reportIntent?: DbReportRecord;
};

export function generateReport({ format, report, ...destination }: ReportDestination & {
  format: unknown;
  report: unknown;
}) {
  // Standalone custody exports have no project publication record.
  if ("reportScope" in destination || "reportIntent" in destination) {
    return invoke<string>("generate_report", { ...destination, format, report });
  }
  return invoke<string>("generate_report", { format, outputPath: destination.outputPath, report });
}

export function getOutputFormats<T>() {
  return invoke<T>("get_output_formats");
}

export function openReportDocument<T>({ path }: { path: string }) {
  return invoke<T>("open_report_document", { path });
}

export function previewReport({ report }: { report: unknown }) {
  return invoke<string>("preview_report", { report });
}

export function projectDbGetReports<T>() {
  return invoke<T>("project_db_get_reports");
}

export function writeReportPackage({ content, ...destination }: ReportDestination & { content: string }) {
  return invoke<string>("write_report_package", { ...destination, content });
}
