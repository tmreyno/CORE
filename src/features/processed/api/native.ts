import { invoke } from "@/infrastructure/tauri/invoke";

export function getAxiomArtifactCategories<T>({ path }: { path: string }) {
  return invoke<T>("get_axiom_artifact_categories", { path });
}

export function getAxiomCaseInfo<T>({ path }: { path: string }) {
  return invoke<T>("get_axiom_case_info", { path });
}

export function getProcessedDbDetails<T>({ path }: { path: string }) {
  return invoke<T>("get_processed_db_details", { path });
}
