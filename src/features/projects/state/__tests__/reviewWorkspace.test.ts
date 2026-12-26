import { expect, it, vi } from "vitest";
import {
  readWorkspace,
  availableSelection,
  sourceKey,
  TextPositions,
} from "../reviewWorkspace";
it("restores only checked project files and ignores legacy tab selections", () => {
  expect(readWorkspace({ selected_entry: {} })).toBeUndefined();
  expect([
    ...availableSelection(["b", "c", "b"], [{ path: "a" }, { path: "b" }]),
  ]).toEqual(["b"]);
  expect([...availableSelection([], [{ path: "a" }])]).toEqual([]);
});
it("bounds positions and ignores invalid modes from a project manifest", () => {
  const state = readWorkspace({
    review_workspace: {
      version: 1,
      positions: [["a", { top: 120, left: -1, bytes: 2 ** 30 }], null],
      modes: [
        ["a", "hex"],
        ["b", "bad"],
      ],
      findingsTab: "notes",
      pendingOnly: true,
    },
  });
  expect(state?.positions).toEqual([
    ["a", { top: 120, left: 0, bytes: 4194304 }],
  ]);
  expect(state?.modes).toEqual([["a", "hex"]]);
  expect(state?.pendingOnly).toBe(true);
  expect(state?.findingsTab).toBe("notes");
  const changed = vi.fn();
  const map = new TextPositions(changed);
  for (let i = 0; i < 105; i++)
    map.set(String(i), { top: i, left: 0, bytes: 128 });
  expect(map.size).toBe(100);
  expect(map.has("4")).toBe(false);
});
it("distinguishes sources after size, segment count or modification changes", () => {
  const file = {
    filename: "A",
    path: "/A",
    container_type: "ad1",
    size: 20,
    modified: "first",
  };
  for (const edit of [
    { modified: "second" },
    { size: 30 },
    { segment_count: 2 },
  ])
    expect(sourceKey(file)).not.toBe(sourceKey({ ...file, ...edit }));
});

it("restores the visible center independently of the last layout", () => {
  const restore = (center?: string) =>
    readWorkspace({ review_workspace: { version: 1, layout: "Report", center } });
  expect(restore("reports")?.center).toBe("reports");
  expect(restore("dashboard")?.center).toBe("dashboard");
  expect(restore("viewer")?.center).toBe("viewer");
  expect(restore("unexpected")?.center).toBe("viewer");
  expect(restore()?.timeline).toBe(true);
});

it("retains saved search dates and rejects malformed filters without widening the search", () => {
  const createdAt = "2026-11-21T12:22:33.400Z";
  const item = { id: "id", name: "first", query: "quoted", createdAt,
    filters: { containerPath: "/case/A.E01", dateRange: { start: createdAt } } };
  const restored = readWorkspace({ review_workspace: { version: 1, search: {
    query: "", saved: { projectId: "project", items: [
      null, item, { ...item, query: "duplicate" },
      { ...item, id: "empty", filters: { containerPath: "" } },
      { ...item, id: "broken", filters: { containerPath: 42 } },
      { ...item, id: "broad", filters: { source: "unknown" } },
      { ...item, id: "range", filters: { sizeRange: { min: "bad" } } },
      { ...item, id: "time", filters: { dateRange: { end: "wrong" } } },
    ] },
  } } });
  expect(restored?.search?.saved).toEqual({ projectId: "project", items: [
    { ...item, createdAt: new Date(createdAt), filters: { ...item.filters, dateRange: { start: new Date(createdAt) } } },
  ] });
});

it("does not broaden an invalid active search or discard independent saved searches", () => {
  const createdAt = "2026-11-21T12:22:33.400Z";
  const item = { id: "saved", name: "safe", query: "safe", createdAt, filters: { containerPath: "/case/A.E01" } };
  const restore = (filters: unknown) => readWorkspace({ review_workspace: { version: 1, search: {
    query: "secret", filters, saved: { projectId: "case", items: [item] },
    resultId: "b", scroll: 300, pages: [{ cursor: "stale", start: 200 }],
  } } })?.search;
  for (const damaged of [null, { containerPath: 123 }, { containerPath: " " }, { fileTypes: [false] },
    { sizeRange: { min: -1 } }, { source: "unknown" }]) {
    const search = restore(damaged);
    expect(search).toMatchObject({ query: "", resultId: "", scroll: 0, pages: [] });
    expect(search?.saved?.items[0].query).toBe("safe");
  }
  expect(restore({ ...item.filters, dateRange: { start: createdAt } })).toMatchObject({
    query: "secret", filters: { ...item.filters, dateRange: { start: new Date(createdAt) } },
    pages: [{ cursor: "stale", start: 200 }],
  });
});
