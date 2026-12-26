import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree/types";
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

// A saved verification issue is a reference to a diagnostic, never an
// instruction to read the native item address from an earlier session.
export function integrityTarget(entry: SelectedEntry, checkedAt: string) {
  return {
    target_path: entryTarget(entry).target_path,
    context: {
      integritySource: entry.containerPath,
      integrityPath: entry.entryPath,
      integrityCheckedAt: checkedAt,
    },
  };
}

export function resolveIntegrityTarget(
  bookmark: Partial<Pick<ProjectBookmark, "context" | "target_path">>,
  files: readonly { path: string }[],
) {
  const context = bookmark.context;
  if (!context || typeof context.integrityCheckedAt !== "string") return;
  const source = context.integritySource;
  const path = context.integrityPath;
  if (
    typeof source === "string" && typeof path === "string" && path &&
    bookmark.target_path === source + "::" + path && files.some((f) => f.path === source)
  ) return { source, path };
}

// Resolve embedded entries only against evidence still present in this project.
export function resolveEntry(bookmark: Partial<Pick<ProjectBookmark,"context" | "target_path">>, files: readonly { path: string }[]) {
  if (bookmark.context?.integrityCheckedAt) return;
  const entry = bookmark.context?.entry as SelectedEntry | undefined;
  if (!entry || entry.isDir || entry.isDiskFile || typeof entry.entryPath !== "string" ||
      typeof entry.name !== "string" || !Number.isFinite(entry.size) ||
      !files.some(file => file.path === entry.containerPath) ||
      entryTarget(entry).target_path !== bookmark.target_path) return;
  return entry;
}
