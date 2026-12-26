import { expect, it } from "vitest";
import { reportTimeline } from "../reportTimeline";
import type { EvidenceGroup } from "../../types";
import type { ActivityLogEntry } from "../../../../../types/project";

const groups = ["/a.ad1", "/a.ad10"].map(path => ({
  primaryFile: { path }, segments: [{ path: path + ".part" }],
})) as EvidenceGroup[];

it("respects timeline visibility and limits partial reports to the chosen sources", () => {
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

it("orders scoped rows by instant and submillisecond precision without merging or mutating records", () => {
  const timestamps = [
    "2024-04-31T00:00:00Z",
    "2024-05-01T00:00:00.0000002Z",
    "2024-04-30T16:00:00.0000001-08:00",
    "2024-05-01T00:00:00.000000100Z",
    "2024-04-29T00:00:00Z",
  ];
  const events = timestamps.map((timestamp, i) => ({
    file_path: i === 4 ? "/a.ad10" : "/a.ad1", timestamp, description: String(i), action: "open",
  })) as ActivityLogEntry[];
  const rows = reportTimeline(events, groups, new Set(["/a.ad1"]), true);
  expect(rows.map(row => row.description)).toEqual(["[open] 2", "[open] 3", "[open] 1", "[open] 0"]);
  expect(rows.map(row => row.timestamp)).toEqual([timestamps[2], timestamps[3], timestamps[1], timestamps[0]]);
  expect(events.map(row => row.timestamp)).toEqual(timestamps);
});
