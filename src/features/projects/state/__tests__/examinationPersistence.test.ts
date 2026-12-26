import { expect, it, vi } from "vitest";
import { mockInvoke } from "@/__tests__/setup";
import { entryTarget, resolveEntry } from "@/features/bookmarks/components/bookmarks/entryTarget";
import { evidenceEvents, savedFocus } from "@/features/examination/components/navigation";
import { bookmarkFinding } from "@/features/reporting/components/report/wizard/utils/bookmarkFinding";
import { nativeReport } from "@/features/reporting/components/report/wizard/utils/nativeReport";
import { createBookmarkManager } from "../useBookmarks";
import { dbSync } from "../../api/useProjectDbSync";
import { createProjectIO } from "../useProjectIO";
import { createProjectState } from "../useProjectState";

vi.mock("@/utils/platform", () => ({ isTauri: true }));
vi.mock("@/features/settings/components/preferences", () => ({ addRecentProject: vi.fn() }));

function session() {
  const { signals, setters } = createProjectState();
  const logger = { logActivity: vi.fn(), flushActivity: vi.fn() };
  const io = createProjectIO(signals, setters, vi.fn(), logger, {
    startAutoSave: vi.fn(), stopAutoSave: vi.fn(),
  });
  const bookmarks = createBookmarkManager(signals, setters, vi.fn(), logger);
  return { signals, io, bookmarks };
}

it("keeps separate message IDs, source addresses and evidence time across save, DB reseeding, reopen and native report conversion", async () => {
  const path = "/case/review.cffx";
  const entry = {
    name: "Archive.ost", containerPath: "/case/evidence/disk.ad1", entryPath: "/Mail/Archive.ost",
    size: 16818176, isDir: false, containerType: "ad1", dataAddr: 2048, itemAddr: 1024,
  };
  const target = entryTarget(entry);
  const timestamp = "2015-03-23T18:44:31.719Z";
  const ids = ["mapi-00200604", "mapi-00201224"];
  let saved = "";
  const writes: string[] = [];
  mockInvoke.mockImplementation(async (command: string, args?: { project?: unknown; bookmark?: { context: string } }) => {
    if (command === "get_app_version") return "1.0.0";
    if (command === "project_db_upsert_bookmark") writes.push(args!.bookmark!.context);
    if (command === "project_db_get_stats") return { totalBookmarks: 0 };
    if (command === "project_save") {
      saved = JSON.stringify(args!.project);
      return { success: true, path };
    }
    if (command === "project_load") return { success: true, project: JSON.parse(saved) };
    return undefined;
  });

  const original = session();
  await original.io.createProject("/case/evidence", "Review");
  for (const id of ids) {
    const examination = { id, title: "Duplicate subject", kind: "message", timestamp, description: "Receipt" };
    original.bookmarks.addBookmark({
      target_type: "file", target_path: target.target_path, name: examination.title, notes: examination.description,
      tags: ["Email"], context: { ...target.context, examination, searchQuery: "Receipt", coverage: "mail" },
    });
  }
  const first = original.signals.project()!.bookmarks[0];
  original.bookmarks.updateBookmark(first.id, { context: { ...first.context, timeline: true } });
  await dbSync.flushPendingWrites();
  expect(writes.map((text) => savedFocus(JSON.parse(text)).initialId)).toEqual([...ids, ids[0]]);
  expect(JSON.parse(writes[2]).timeline).toBe(true);
  const result = await original.io.saveProject({ rootPath: "/case/evidence", hashHistory: new Map() }, path);
  expect(result.success).toBe(true);

  const reopened = session();
  writes.length = 0;
  const loaded = await reopened.io.loadProject(path);
  expect(loaded.error).toBeUndefined();
  await dbSync.flushPendingWrites();
  const bookmarks = reopened.signals.project()!.bookmarks;
  expect(bookmarks).toHaveLength(2);
  expect(writes.map((text) => JSON.parse(text))).toEqual(bookmarks.map((b) => b.context));
  bookmarks.forEach((bookmark, index) => {
    expect(resolveEntry(bookmark, [{ path: entry.containerPath }])).toEqual(entry);
    expect(savedFocus(bookmark.context)).toEqual({ initialId: ids[index], query: "Receipt", coverage: "mail" });
  });
  expect(evidenceEvents(bookmarks)).toMatchObject([{ timestamp, details: { recordId: ids[0] } }]);
  const report = nativeReport({
    findings: bookmarks.map(bookmarkFinding), timeline: [], chain_of_custody: [], appendices: [],
  });
  expect(report.findings[0].finding_id).not.toBe(report.findings[1].finding_id);
  report.findings.forEach((finding, index) => {
    expect(finding.related_files).toEqual([target.target_path]);
    expect(finding.timestamps).toEqual([timestamp]);
    expect(finding.description).toContain(ids[index]);
    expect(finding.description).toContain("Receipt");
  });
});
