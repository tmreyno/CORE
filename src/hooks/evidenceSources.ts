import { invoke } from "@tauri-apps/api/core";
import type { DiscoveredFile } from "../types";
import { getDirname } from "../utils/pathUtils";

/** Scan each parent once. Never import siblings of individually selected images. */
export async function resolveEvidenceSources(paths: string[]) {
  const folders = new Set<string>();
  const images = new Map<string, Set<string>>();
  for (const path of new Set(paths)) {
    if (await invoke<boolean>("path_is_directory", { path })) folders.add(path);
    else {
      const parent = getDirname(path);
      if (!parent) throw new Error("Cannot resolve the folder for " + path);
      const selected = images.get(parent) ?? new Set<string>();
      selected.add(path);
      images.set(parent, selected);
    }
  }
  const files = new Map<string, DiscoveredFile>();
  for (const dirPath of folders) {
    for (const file of await invoke<DiscoveredFile[]>(
      "scan_directory_recursive",
      { dirPath },
    ))
      files.set(file.path, file);
  }
  for (const [dirPath, selected] of images) {
    for (const file of await invoke<DiscoveredFile[]>("scan_directory", {
      dirPath,
    }))
      if (selected.has(file.path)) files.set(file.path, file);
    for (const path of selected)
      if (!files.has(path))
        throw new Error(
          "Select a supported image or its first segment — " + path,
        );
  }
  return [...files.values()];
}
