import { expect, it } from "vitest";
import { entryTarget, integrityTarget, resolveEntry, resolveIntegrityTarget } from "../entryTarget";

const entry = {
  name: "Dispatch.txt", entryPath: "records/Dispatch.txt", size: 88,
  containerPath: "/case/Records.zip", isDir: false, isArchiveEntry: true,
};
const files = [{ path: entry.containerPath }];
const bookmark = {
  id: "b1", name: entry.name, target_type: "file" as const,
  created_at: "", created_by: "", ...entryTarget(entry),
};

it("reopens the exact archive entry after serialization", () => {
  expect(bookmark.target_path).toBe("/case/Records.zip::records/Dispatch.txt");
  expect(resolveEntry(JSON.parse(JSON.stringify(bookmark)), files)).toEqual(entry);
});

it("does not open stale or mismatched bookmark sources", () => {
  expect(resolveEntry(bookmark, [{ path: "/other/Records.zip" }])).toBeUndefined();
  expect(resolveEntry({ ...bookmark, target_path: "Ledger.csv" }, files)).toBeUndefined();
  expect(resolveEntry({ ...bookmark, context: { entry: { ...entry, isDiskFile: true } } }, files)).toBeUndefined();
});

it("retains direct paths for case documents", () => {
  const disk = { ...entry, isDiskFile: true, entryPath: "/case/Dispatch.txt" };
  expect(entryTarget(disk).target_path).toBe(disk.entryPath);
  expect(resolveEntry({ ...bookmark, ...entryTarget(disk) }, files)).toBeUndefined();
});

it("routes integrity findings to the saved diagnostic without reviving old block addresses", () => {
  const target = integrityTarget({ ...entry, itemAddr: 12, dataAddr: 18 }, "2026-01-01T12:00:00Z");
  expect(target.context).not.toHaveProperty("entry");
  expect(resolveEntry(target, files)).toBeUndefined();
  expect(resolveIntegrityTarget(target, files)).toEqual({ source: entry.containerPath, path: entry.entryPath });
  expect(resolveIntegrityTarget(target, [])).toBeUndefined();
  expect(resolveIntegrityTarget({ ...target, target_path: "other" }, files)).toBeUndefined();
  expect(resolveEntry({ ...target, context: { ...target.context, entry } }, files)).toBeUndefined();
});
