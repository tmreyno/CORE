import type { DbCocItem, DbCocTransfer, DbCollectedItem, DbEvidenceCollection } from "@/types/projectDb";
import { invoke } from "@/infrastructure/tauri/invoke";

export function exportEvidenceCollection({ caseNumber, data, format, outputPath }: { caseNumber: string; data: unknown; format: string; outputPath: string }) {
  return invoke<string>("export_evidence_collection", { caseNumber, data, format, outputPath });
}

export function generateReport({ format, outputPath, report }: { format: unknown; outputPath: string; report: unknown }) {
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

export function projectDbDeleteEvidenceCollection<T>({ id }: { id: string }) {
  return invoke<T>("project_db_delete_evidence_collection", { id });
}

export function projectDbExportEvidenceCollectionPackage({ collectionId, outputPath }: { collectionId: string; outputPath: string }) {
  return invoke<string>("project_db_export_evidence_collection_package", { collectionId, outputPath });
}

export function projectDbGetAllCocTransfers<T>() {
  return invoke<T>("project_db_get_all_coc_transfers");
}

export function projectDbGetEvidenceCollectionById<T>({ id }: { id: string }) {
  return invoke<T>("project_db_get_evidence_collection_by_id", { id });
}

export function projectDbGetReports<T>() {
  return invoke<T>("project_db_get_reports");
}

export function projectDbImportEvidenceCollectionPackage<T>({ inputPath }: { inputPath: string }) {
  return invoke<T>("project_db_import_evidence_collection_package", { inputPath });
}

export function projectDbUpdateEvidenceCollectionStatus<T>({ id, newStatus }: { id: string; newStatus: string }) {
  return invoke<T>("project_db_update_evidence_collection_status", { id, newStatus });
}

export function projectDbUpsertCocItem<T>({ record }: { record: DbCocItem }) {
  return invoke<T>("project_db_upsert_coc_item", { record });
}

export function projectDbUpsertCocTransfer<T>({ record }: { record: DbCocTransfer }) {
  return invoke<T>("project_db_upsert_coc_transfer", { record });
}

export function projectDbUpsertCollectedItem<T>({ record }: { record: DbCollectedItem }) {
  return invoke<T>("project_db_upsert_collected_item", { record });
}

export function projectDbUpsertEvidenceCollection<T>({ record }: { record: DbEvidenceCollection }) {
  return invoke<T>("project_db_upsert_evidence_collection", { record });
}
