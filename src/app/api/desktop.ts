import { invoke } from "@/infrastructure/tauri/invoke";

/** The menu needs the outcome, while counts stay in the native cleanup result. */
export async function cleanupPreviewCache(): Promise<void> {
  await invoke("cleanup_preview_cache");
}

export function collectSupportLogs(destPath: string): Promise<string> {
  return invoke<string>("collect_support_logs", { destPath });
}

export function writeTextFile(path: string, content: string): Promise<void> {
  return invoke<void>("write_text_file", { path, content });
}
