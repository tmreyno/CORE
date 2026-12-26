import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree";
import type { ProjectBookmark } from "@/types/project";

export function entryTarget(entry: SelectedEntry) {
  if (entry.isDiskFile || entry.entryPath === entry.containerPath) {
    return { target_path: entry.entryPath, context: {} };
  }
  return {
    target_path: `${entry.containerPath}::${entry.entryPath}`,
    context: { entry },
  };
}

// Resolve embedded entries only against evidence still present in this project.
export function resolveEntry(bookmark: Partial<Pick<ProjectBookmark,"context" | "target_path">>, files: readonly { path: string }[]) {
  const entry = bookmark.context?.entry as SelectedEntry | undefined;
  if (!entry || entry.isDir || entry.isDiskFile || typeof entry.entryPath !== "string" ||
      typeof entry.name !== "string" || !Number.isFinite(entry.size) ||
      !files.some(file => file.path === entry.containerPath) ||
      entryTarget(entry).target_path !== bookmark.target_path) return;
  return entry;
}
