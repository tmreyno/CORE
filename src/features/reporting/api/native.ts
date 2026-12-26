import type { ReportProjectScope } from "@/features/projects/api/useProjectDbSync";
import { invoke } from "@/infrastructure/tauri/invoke";

export function generateReport(args: {
  format: unknown;
  outputPath: string;
  report: unknown;
  reportScope?: ReportProjectScope;
}) {
  const { format, outputPath, report, reportScope } = args;
  return "reportScope" in args
    ? invoke<string>("generate_report", { format, outputPath, report, reportScope })
    : invoke<string>("generate_report", { format, outputPath, report });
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

export function writeReportPackage({
  outputPath,
  content,
  reportScope,
}: {
  outputPath: string;
  content: string;
  reportScope?: ReportProjectScope;
}) {
  return invoke<string>("write_report_package", { outputPath, content, reportScope });
}
