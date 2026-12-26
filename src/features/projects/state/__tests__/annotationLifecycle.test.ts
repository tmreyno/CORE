import { expect, it, vi } from "vitest";
import { mockInvoke } from "@/__tests__/setup";
import review from "../../../../../tests/fixtures/projects/review-v2.cffx?raw";
import { dbSync } from "../../api/useProjectDbSync";
import { createBookmarkManager } from "../useBookmarks";
import { createNoteManager } from "../useNotes";
import { createProjectIO, parseBrowserProjectFile } from "../useProjectIO";
import { createMarkModified, createProjectState } from "../useProjectState";

vi.mock("@/utils/platform", () => ({ isTauri: true }));
vi.mock("@/features/settings/components/preferences", () => ({ addRecentProject: vi.fn() }));
vi.mock("@/utils/telemetry", () => ({ logAuditAction: vi.fn() }));

function session() {
  const { signals, setters } = createProjectState();
  const markModified = createMarkModified(signals, setters);
  const logger = { logActivity: vi.fn(), flushActivity: vi.fn() };
  const io = createProjectIO(signals, setters, markModified, logger, {
    startAutoSave: vi.fn(), stopAutoSave: vi.fn(),
  });
  return {
    io, signals, setters,
    notes: createNoteManager(signals, setters, markModified, logger),
    bookmarks: createBookmarkManager(signals, setters, markModified, logger),
  };
}

it.each(["published", "interrupted", "rejected"])(
  "recovers a tagged note and the last bookmark deletion when a save is %s",
  async outcome => {
    const path = "/case/review.cffx";
    const { project } = parseBrowserProjectFile(review, path);
    const target = {
      target_type: "file" as const, target_path: project.tabs[0].file_path,
      created_by: "Examiner", created_at: project.saved_at,
    };
    const note = {
      ...target, id: "n", title: "Sector", content: "Original", modified_at: project.saved_at,
      context: { offset: 512, selection: [512, 574] }, tags: [] as string[],
    };
    project.notes = [note];
    project.bookmarks = [{ ...target, id: "b", name: "Original selection" }];
    project.tags = [{ id: "t", name: "Review", color: "#ffaa33", created_at: project.saved_at }];

    // Keep the serialized manifest separate from the database edits. As in
    // SQLite, a write during publication belongs to both possible snapshots.
    let manifest = JSON.stringify(project);
    const notes = new Map<string, typeof note>();
    const removed = new Map<string, string>();
    mockInvoke.mockImplementation(async (command, args) => {
      switch (command) {
        case "get_current_username": return "Examiner";
        case "get_app_version": return "1.0.0";
        case "project_load": return { success: true, project: JSON.parse(manifest) };
        case "project_db_open": return "/case/review.ffxdb";
        case "project_db_get_sessions": return [];
        case "project_db_get_stats":
          return { totalBookmarks: removed.size ? 0 : 1, totalNotes: 1, totalTags: 1 };
        case "project_save": {
          const snapshot = JSON.stringify(args.project);
          first.notes.updateNote("n", { content: "Edited", tags: ["Review"] });
          first.bookmarks.removeBookmark("b");
          if (outcome === "rejected") throw new Error("Write interrupted");
          if (outcome === "interrupted") return { success: false, error: "Write interrupted" };
          manifest = snapshot;
          return { success: true, path };
        }
        case "project_db_upsert_note":
          for (const token of args.generations) {
            notes.set(token, {
              ...note, content: args.note.content, modified_at: args.note.modifiedAt,
              tags: args.labels, context: args.context,
            });
          }
          return;
        case "project_db_delete_bookmark":
          for (const token of args.generations) removed.set(token, args.id);
          return;
        case "project_db_recover_annotations": {
          const edited = notes.get(args.generation);
          const deleted = removed.get(args.generation);
          if (!edited && !deleted) return null;
          return {
            bookmarks: [], notes: edited ? [edited] : [], tags: [],
            deleted: { bookmarks: deleted ? [deleted] : [], notes: [], tags: [] },
          };
        }
      }
    });

    const first = session();
    expect((await first.io.loadProject(path)).error).toBeUndefined();
    const result = await first.io.saveProject({ rootPath: "/case", hashHistory: new Map() }, path);
    expect(result.success).toBe(false);
    expect(result.error).toMatch(outcome === "published" ? /save again/i : /write interrupted/i);
    expect(first.signals.modified()).toBe(true);
    expect(first.signals.project()?.notes[0].content).toBe("Edited");
    expect(first.signals.project()?.bookmarks).toEqual([]);
    await dbSync.flushPendingWrites();
    const stale = JSON.parse(manifest);
    expect(stale.notes[0].content).toBe("Original");
    expect(stale.bookmarks).toHaveLength(1);
    if (outcome === "published") expect(stale.custom_data.annotation_generation).toBeTruthy();
    else expect(stale.saved_at).toBe(project.saved_at);

    // Simulate a restart without a final save. A zero bookmark count must
    // not cause the stale bookmark in the manifest to be seeded again.
    const next = session();
    expect((await next.io.loadProject(path)).error).toBeUndefined();
    await dbSync.flushPendingWrites();
    const token = stale.custom_data?.annotation_generation ?? project.saved_at;
    expect(mockInvoke).toHaveBeenCalledWith("project_db_recover_annotations", {
      generation: JSON.stringify([project.project_id, token]),
    });
    const recovered = next.signals.project()!;
    expect(recovered.bookmarks).toEqual([]);
    expect(recovered.notes).toMatchObject([{ id: "n", content: "Edited", tags: ["Review"], context: note.context }]);
    expect(recovered.tags).toEqual(project.tags);
    expect(mockInvoke.mock.calls.some(([cmd]) => cmd === "project_db_upsert_bookmark")).toBe(false);
  },
);

it.each(["returned", "rejected"])(
  "does not dirty an unchanged project or overwrite a replacement session on a %s failure",
  async mode => {
    const { io, signals, setters } = session();
    const { project, path } = parseBrowserProjectFile(review, "/case/review.cffx");
    const options = { rootPath: "/case", hashHistory: new Map() };
    setters.setProject(project);
    setters.setProjectPath(path);
    setters.setCurrentSessionId("first");
    const replacement = { ...project, name: "Reopened" };
    let replace = false;
    mockInvoke.mockImplementation(async command => {
      if (command === "get_app_version") return "1.0.0";
      if (command !== "project_save") return;
      if (replace) {
        setters.setProject(replacement);
        setters.setCurrentSessionId("second");
        setters.setError("Owned by the new session");
        setters.setLoading(true);
      }
      if (mode === "rejected") throw new Error("Write failed");
      return { success: false, error: "Write failed" };
    });

    await expect(io.saveProject(options, path)).resolves.toMatchObject({ success: false, error: "Write failed" });
    expect(signals.project()).toBe(project);
    expect(signals.modified()).toBe(false);
    expect(signals.loading()).toBe(false);

    replace = true;
    await expect(io.saveProject(options, path)).resolves.toMatchObject({ success: false });
    expect(signals.project()).toBe(replacement);
    expect(signals.currentSessionId()).toBe("second");
    expect(signals.modified()).toBe(false);
    expect(signals.error()).toBe("Owned by the new session");
    expect(signals.loading()).toBe(true);
  },
);
