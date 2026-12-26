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
