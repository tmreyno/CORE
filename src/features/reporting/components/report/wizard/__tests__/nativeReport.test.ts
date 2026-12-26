import { expect, it } from "vitest";
import type { ForensicReport } from "../../types";
import { nativeReport } from "../utils/nativeReport";

it("converts annotated bookmarks for the renderer without changing portable findings", () => {
  const source = {
    findings: [{
      id: "finding-bm-1", title: "Check dispatch", description: "Review approval",
      category: "Bookmark", severity: "Informational", artifact_paths: ["Records.zip::Dispatch.txt"],
      timestamps: [], evidence_refs: ["EV001"], analysis: "",
    }],
    timeline: [], chain_of_custody: [], appendices: [],
  } satisfies Partial<ForensicReport>;
  const result = nativeReport(source);
  expect(result.findings[0]).toMatchObject({
    finding_id: "finding-bm-1", category: "Other", severity: "Info", notes: "Category: Bookmark",
    related_files: ["Records.zip::Dispatch.txt"], supporting_evidence: ["EV001"], exhibits: [],
  });
  expect(source.findings[0].severity).toBe("Informational");
});

it("keeps activity in the timeline and renders database tables as labeled records", () => {
  const result = nativeReport({
    findings: [], chain_of_custody: [],
    timeline: [{ timestamp: "2026-12-25T00:00:00Z", source: "Tester", event_type: "session", description: "Opened" }],
    appendices: [{
      appendix_id: "A", title: "Files", content_type: "Markdown",
      content: "### File details\n\n| File | Size |\n| --- | ---: |\n| Ledger.csv | 58 |",
    }],
  });
  expect(result.chain_of_custody).toEqual([]);
  expect(result.timeline[0].timestamp_type).toBe("session");
  expect(result.appendices[0].content).toBe("File details\n\nFile: Ledger.csv · Size: 58");
});

it("restores the original table cell text exactly once for native renderers", () => {
  const result = nativeReport({
    findings: [], chain_of_custody: [], timeline: [],
    appendices: [{
      appendix_id: "A", title: "Files", content_type: "Markdown",
      content: "| Source | Notes |\n| --- | --- |\n| A&#124;B &amp; C | &lt;tag&gt;&#10;&amp;lt; |",
    }],
  });
  expect(result.appendices[0].content).toBe("Source: A|B & C · Notes: <tag>\n&lt;");
});
