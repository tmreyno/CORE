import { invoke } from "@/infrastructure/tauri/invoke";

export function generateReport({
  format,
  outputPath,
  report,
}: {
  format: unknown;
  outputPath: string;
  report: unknown;
}) {
  return invoke<string>("generate_report", { format, outputPath, report });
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

export function writeReportPackage({ outputPath, content }: { outputPath: string; content: string }) {
  return invoke<string>("write_report_package", { outputPath, content });
}
