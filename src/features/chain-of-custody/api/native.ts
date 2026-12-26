import type { DbCocAmendment, DbCocItem, DbCocTransfer, DbCollectedItem, DbEvidenceCollection } from "@/types/projectDb";
import { invoke } from "@/infrastructure/tauri/invoke";

export function exportEvidenceCollection({
  caseNumber,
  data,
  format,
  outputPath,
}: {
  caseNumber: string;
  data: unknown;
  format: string;
  outputPath: string;
}) {
  return invoke<string>("export_evidence_collection", { caseNumber, data, format, outputPath });
}

export function projectDbDeleteEvidenceCollection<T>({ id }: { id: string }) {
  return invoke<T>("project_db_delete_evidence_collection", { id });
}

export function projectDbExportEvidenceCollectionPackage({
  collectionId,
  outputPath,
}: {
  collectionId: string;
  outputPath: string;
}) {
  return invoke<string>("project_db_export_evidence_collection_package", { collectionId, outputPath });
}

export function projectDbGetAllCocTransfers<T>() {
  return invoke<T>("project_db_get_all_coc_transfers");
}

export function projectDbGetEvidenceCollectionById<T>({ id }: { id: string }) {
  return invoke<T>("project_db_get_evidence_collection_by_id", { id });
}

export function projectDbImportEvidenceCollectionPackage<T>({ inputPath }: { inputPath: string }) {
  return invoke<T>("project_db_import_evidence_collection_package", { inputPath });
}

export function projectDbUpdateEvidenceCollectionStatus<T>({
  id,
  newStatus,
}: {
  id: string;
  newStatus: string;
}) {
  return invoke<T>("project_db_update_evidence_collection_status", { id, newStatus });
}

export function projectDbSyncCocItems({
  items,
  performedBy,
}: {
  items: { item: DbCocItem; transfers: DbCocTransfer[] }[];
  performedBy?: string;
}) {
  return invoke<void>("project_db_sync_coc_items", { items, performedBy });
}

export function projectDbAmendCocItem({
  cocItemId, fieldName, oldValue, newValue, amendedByInitials, reason,
}: {
  cocItemId: string;
  fieldName: string;
  oldValue: string;
  newValue: string;
  amendedByInitials: string;
  reason: string;
}) {
  return invoke<DbCocAmendment>("project_db_amend_coc_item", {
    cocItemId, fieldName, oldValue, newValue, amendedByInitials, reason,
  });
}

export function projectDbLockCocItem({ id, lockedBy }: { id: string; lockedBy: string }) {
  return invoke<string>("project_db_lock_coc_item", { id, lockedBy });
}

export function projectDbDeleteCocItem({
  id, voidedBy, reason,
}: {
  id: string;
  voidedBy: string;
  reason: string;
}) {
  return invoke<void>("project_db_delete_coc_item", { id, voidedBy, reason });
}

export function projectDbUpsertCollectedItem<T>({ record }: { record: DbCollectedItem }) {
  return invoke<T>("project_db_upsert_collected_item", { record });
}

export function projectDbUpsertEvidenceCollection<T>({ record }: { record: DbEvidenceCollection }) {
  return invoke<T>("project_db_upsert_evidence_collection", { record });
}
