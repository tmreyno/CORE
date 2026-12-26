import { expect, it } from "vitest";
import { reportTimeline } from "../reportTimeline";
import type { EvidenceGroup } from "../../types";
import type { ActivityLogEntry } from "../../../../../types/project";

it("respects timeline visibility and limits partial reports to the chosen sources", () => {
  const groups = ["/a.ad1", "/a.ad10"].map(path => ({
    primaryFile: { path }, segments: [{ path: path + ".part" }],
  })) as EvidenceGroup[];
  const events = [
    { file_path: "/a.ad1::docs/file" },
    { file_path: "/a.ad1.part" },
    { file_path: "docs/file", details: { containerPath: "/a.ad1" } },
    { file_path: "/a.ad10" },
    { file_path: "/a.ad10::docs/file" },
    { description: "Project-wide event" },
  ] as ActivityLogEntry[];
  const one = new Set(["/a.ad1"]);
  const all = new Set(groups.map(g => g.primaryFile.path));
  expect(reportTimeline(events, groups, one, true).map(e => e.artifact_path))
    .toEqual(["/a.ad1::docs/file", "/a.ad1.part", "docs/file"]);
  expect(reportTimeline(events, groups, all, false)).toEqual([]);
  expect(reportTimeline(events, groups, all, true)).toHaveLength(events.length);
  expect(reportTimeline(events, groups, new Set(), true)).toEqual([]);
});
