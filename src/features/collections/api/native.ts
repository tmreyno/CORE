import { invoke } from "@/infrastructure/tauri/invoke";

export function projectDbGetEvidenceFiles<T>() {
  return invoke<T>("project_db_get_evidence_files");
}

export function projectDbGetHashesForFile<T>({ fileId }: { fileId: string }) {
  return invoke<T>("project_db_get_hashes_for_file", { fileId });
}

export function projectDbGetVerificationsForHash<T>({ hashId }: { hashId: string }) {
  return invoke<T>("project_db_get_verifications_for_hash", { hashId });
}
