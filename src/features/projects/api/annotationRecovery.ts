// A new generation is saved with each JSON snapshot. Old manifests use their
// existing save stamp until their first save. No wall-clock ordering is needed.
import { invoke } from "@/infrastructure/tauri/invoke";
import type { FFXProject } from "@/types/project";

function annotationGeneration(project?: FFXProject): string | undefined {
  if (!project?.project_id) return undefined;
  const token = project.custom_data?.annotation_generation;
  const generation = typeof token === "string" && token ? token : project.saved_at;
  return generation ? JSON.stringify([project.project_id, generation]) : undefined;
}

// An edit made after invoking save must survive either outcome, including
// process termination between the atomic file rename and the IPC reply.
let saving: FFXProject | undefined;
export function beginAnnotationSave(snapshot: FFXProject): void {
  saving = snapshot;
}

export function endAnnotationSave(): void {
  saving = undefined;
}

export function annotationGenerations(project?: FFXProject): string[] | undefined {
  const current = annotationGeneration(project);
  if (!current) return undefined;
  const pending = saving?.project_id === project?.project_id ? annotationGeneration(saving) : undefined;
  return pending && current !== pending ? [current, pending] : [current];
}

type Changes = Pick<FFXProject, "bookmarks" | "notes" | "tags"> & {
  deleted: Record<"bookmarks" | "notes" | "tags", string[]>;
};

function merge<T extends { id: string }>(previous: T[], edits: T[], removed: string[]): T[] {
  if (!edits.length && !removed.length) return previous;
  const byId = new Map(previous.map(row => [row.id, row]));
  if (byId.size !== previous.length) throw new Error("Duplicate annotation IDs in project");
  for (const id of removed) byId.delete(id);
  for (const edit of edits) byId.set(edit.id, edit);
  return Array.from(byId.values());
}

export async function recoverAnnotations(project: FFXProject): Promise<void> {
  const generation = annotationGeneration(project);
  if (!generation) return;
  const changes = await invoke<Changes | null>("project_db_recover_annotations", { generation });
  if (changes == null) return;
  // Build all three lists before publishing any change. Fail closed on read
  // errors so a stale manifest cannot seed over committed edits or deletions.
  const bookmarks = merge(project.bookmarks ?? [], changes.bookmarks, changes.deleted.bookmarks);
  const notes = merge(project.notes ?? [], changes.notes, changes.deleted.notes);
  const tags = merge(project.tags ?? [], changes.tags, changes.deleted.tags);
  Object.assign(project, { bookmarks, notes, tags });
}
