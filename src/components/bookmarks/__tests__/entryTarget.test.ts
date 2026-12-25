import { expect, it } from "vitest";
import { entryTarget, resolveEntry } from "../entryTarget";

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
