import { render } from "solid-js/web";
import { it, expect, vi } from "vitest";
import { Findings, asFinding } from "./Findings";
import { readiness } from "@/features/reporting/components/report/wizard/steps/ReportReadiness";
import type { ProjectBookmark, ProjectNote } from "@/types/project";
import type { ReportWizardProps } from "@/features/reporting/components/report/wizard/types";

const common = {
  id: "same",
  target_type: "file" as const,
  target_path: "a.ad1::file",
  created_by: "test",
  created_at: "2026-01-01",
};
const bookmark: ProjectBookmark = {
  ...common,
  name: "Receipt",
  tags: ["Reviewed"],
  context: { searchQuery: "invoice" },
};
const note: ProjectNote = {
  ...common,
  title: "Follow up",
  content: "Check date",
  modified_at: common.created_at,
  priority: "high",
};
it("keeps notes and bookmarks distinct and excludes filtered selections from bulk actions", () => {
  const host = document.createElement("div");
  document.body.append(host);
  const report = vi.fn(),
    update = vi.fn();
  const dispose = render(
    () => (
      <Findings
        bookmarks={[bookmark]}
        notes={[note]}
        open={vi.fn()}
        report={report}
        update={update}
      />
    ),
    host,
  );
  const click = (text: string) =>
    Array.from(host.querySelectorAll("button"))
      .find((b) => b.textContent?.includes(text))!
      .click();
  try {
    expect(host.textContent).toContain("1 of 2 reviewed");
    click("Select all 2");
    click("New report");
    expect(report).toHaveBeenCalledWith([asFinding(bookmark), asFinding(note)]);
    expect(asFinding(note).severity).toBe("High");
    expect(asFinding(bookmark).category).toBe("Bookmark");
    const filter = host.querySelector<HTMLInputElement>("input[type=search]")!;
    filter.value = "invoice";
    filter.dispatchEvent(new Event("input", { bubbles: true }));
    expect(host.textContent).not.toContain("Follow up");
    expect(host.textContent).toContain("0 selected");
    click("Select all 1");
    click("Mark unreviewed");
    expect(update).toHaveBeenCalledExactlyOnceWith(bookmark, []);
  } finally {
    dispose();
    host.remove();
  }
});
it("distinguishes unavailable, incomplete, stale, mismatched and excluded evidence", () => {
  const sources = new Set(["a", "b", "c", "d", "e"]);
  const props = {
    unavailable: ["a"],
    fileHashMap: new Map([
      ["c", { verified: true, fromProjectCache: true }],
      ["d", { verified: false }],
      ["e", { verified: true }],
    ]),
    fileInfoMap: new Map([["b", { ad1: { missing_segments: [".ad2"] } }]]),
  } as unknown as ReportWizardProps;
  expect(readiness(props, sources, sources, [asFinding(note)])).toEqual([
    "Source unavailable — a",
    "Missing segments .ad2 — b",
    "No current verification — c",
    "Hash mismatch — d",
    "Follow up references evidence outside the report — a.ad1",
  ]);
});
