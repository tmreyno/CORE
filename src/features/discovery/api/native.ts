import { invoke } from "@/infrastructure/tauri/invoke";

export function discoverCaseDocuments<T>({
  evidencePath,
  previewOnly,
}: {
  evidencePath: string;
  previewOnly: boolean | null | undefined;
}) {
  return invoke<T>("discover_case_documents", { evidencePath, previewOnly });
}

export function findCaseDocumentFolders({ evidencePath }: { evidencePath: string }) {
  return invoke<string[]>("find_case_document_folders", { evidencePath });
}

export function findCaseDocuments<T>({ dirPath, recursive }: { dirPath: string; recursive: boolean }) {
  return invoke<T>("find_case_documents", { dirPath, recursive });
}

export function findCocForms<T>({ dirPath, recursive }: { dirPath: string; recursive: boolean }) {
  return invoke<T>("find_coc_forms", { dirPath, recursive });
}
