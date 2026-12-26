import { describe, expect, it, vi } from "vitest";
import { mockInvoke } from "../../../__tests__/setup";
import type { FFXProject } from "../../../types/project";
import { seedDatabaseFromProject } from "../useProjectDbRead";
import { beginAnnotationSave, endAnnotationSave } from "../annotationRecovery";
import { dbSync } from "../useProjectDbSync";

vi.mock("../../../utils/platform", () => ({ isTauri: true }));

function snapshot() {
  return {
    project_id: "case-a", saved_at: "2026-01-01T00:00:00Z",
    custom_data: { annotation_generation: "save-a" },
    bookmarks: [{ id: "b", name: "old" }, { id: "unrelated", name: "preserved" }],
    notes: [{ id: "n", title: "old" }],
    tags: [{ id: "t", name: "old" }],
  } as unknown as FFXProject;
}

describe("annotation recovery before project seeding", () => {
  it("replays committed edits and additions from this snapshot, preserving unrelated rows and positions", async () => {
    const project = snapshot();
    const changes = {
      bookmarks: [{ id: "b", name: "new", context: { offset: 1234 }, tags: ["review"] }, { id: "new", name: "added" }],
      notes: [{ id: "n", title: "edited", content: "contents", tags: ["review"], context: { entry: 8 } }],
      tags: [{ id: "t", name: "review", color: "#ffaa33" }],
      deleted: { bookmarks: [], notes: [], tags: [] },
    };
    mockInvoke.mockImplementation(async (command: string) =>
      command === "project_db_recover_annotations" ? changes : { totalBookmarks: 2, totalNotes: 1, totalTags: 1 });
    await seedDatabaseFromProject(project);
    expect(mockInvoke).toHaveBeenCalledWith("project_db_recover_annotations", {
      generation: JSON.stringify(["case-a", "save-a"]),
    });
    expect(project.bookmarks).toEqual([changes.bookmarks[0], { id: "unrelated", name: "preserved" }, changes.bookmarks[1]]);
    expect(project.notes).toEqual(changes.notes);
    expect(project.tags).toEqual(changes.tags);
    await seedDatabaseFromProject(project);
    expect(project.bookmarks).toHaveLength(3);
  });

  it("does not reseed the last deleted rows, including when reopening an older manifest", async () => {
    const project = snapshot();
    delete project.custom_data;
    mockInvoke.mockImplementation(async (command: string) =>
      command === "project_db_recover_annotations" ? {
        bookmarks: [], notes: [], tags: [], deleted: { bookmarks: ["b", "unrelated"], notes: ["n"], tags: ["t"] },
      } : { totalBookmarks: 0, totalNotes: 0, totalTags: 0 });
    await seedDatabaseFromProject(project);
    expect(mockInvoke).toHaveBeenCalledWith("project_db_recover_annotations", {
      generation: JSON.stringify(["case-a", project.saved_at]),
    });
    expect([project.bookmarks, project.notes, project.tags]).toEqual([[], [], []]);
    expect(mockInvoke.mock.calls.some(([name]) => name.startsWith("project_db_upsert_"))).toBe(false);
  });

  it("aborts before seeding if reading the committed changes fails", async () => {
    const project = snapshot();
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === "project_db_recover_annotations") throw new Error("read error");
      return { totalBookmarks: 0 };
    });
    await expect(seedDatabaseFromProject(project)).rejects.toThrow("read error");
    expect(project).toEqual(snapshot());
    expect(mockInvoke).toHaveBeenCalledTimes(1);
  });

  it("preserves an edit across either save outcome and clears the pending scope afterwards", async () => {
    const project = snapshot();
    mockInvoke.mockResolvedValue(undefined);
    beginAnnotationSave({ ...project, custom_data: { annotation_generation: "save-b" } });
    try {
      dbSync.deleteTag("t", project);
      dbSync.deleteTag("t", { ...project, project_id: "other" });
    } finally {
      endAnnotationSave();
    }
    dbSync.deleteTag("t", project);
    await dbSync.flushPendingWrites();
    const before = JSON.stringify(["case-a", "save-a"]);
    const after = JSON.stringify(["case-a", "save-b"]);
    expect(mockInvoke.mock.calls[0][1]).toMatchObject({ generations: [before, after] });
    expect(mockInvoke.mock.calls[1][1]).toMatchObject({ generations: [JSON.stringify(["other", "save-a"])] });
    expect(mockInvoke.mock.calls[2][1]).toMatchObject({ generations: [before] });
  });

  it("sends labels, note context and a shared snapshot identity on each edit and deletion", async () => {
    const project = snapshot();
    const note = { ...project.notes[0], tags: ["a", "b"], context: { path: "item" } };
    mockInvoke.mockResolvedValue(undefined);
    dbSync.upsertBookmark({ ...project.bookmarks[0], tags: ["b"] }, project);
    dbSync.upsertNote(note, project);
    dbSync.upsertTag(project.tags[0], project);
    dbSync.deleteBookmark("b", project);
    dbSync.deleteNote("n", project);
    dbSync.deleteTag("t", project);
    await dbSync.flushPendingWrites();
    expect(mockInvoke).toHaveBeenCalledTimes(6);
    for (const [, args] of mockInvoke.mock.calls) {
      expect(args).toMatchObject({ generations: [JSON.stringify(["case-a", "save-a"])] });
    }
    expect(mockInvoke.mock.calls[0][1]).toMatchObject({ labels: ["b"] });
    expect(mockInvoke.mock.calls[1][1]).toMatchObject({ labels: ["a", "b"], context: note.context });
  });
});
