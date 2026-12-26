import { render } from "solid-js/web";
import { it, expect, vi } from "vitest";
import { mockInvoke } from "../../__tests__/setup";
import { ReportHistory } from "./ReportHistory";
import {
  revisionConfig,
  readRevision,
  restoreRevision,
} from "./wizard/revision";
import { useWizardState } from "./wizard/useWizardState";
import { createRoot } from "solid-js";
vi.mock("../../utils/platform", async (original) => ({
  ...(await original<typeof import("../../utils/platform")>()),
  isTauri: true,
}));

it("finds an issued document after reopen, displays its path once, and opens only on request", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const row = {
    id: "r1",
    title: "Investigation",
    outputPath: "/case/report.pdf",
    format: "pdf",
    generatedAt: "2026-01-01T00:00:00Z",
    generatedBy: "Examiner",
    status: "completed",
  };
  mockInvoke.mockResolvedValueOnce([row]);
  const start = vi.fn();
  const dispose = render(
    () => (
      <ReportHistory
        records={[]}
        onNew={start}
        onClose={vi.fn()}
        onFindings={vi.fn()}
        onProject={vi.fn()}
      />
    ),
    host,
  );
  try {
    await vi.waitFor(() => expect(host.textContent).toContain(row.outputPath));
    expect(host.querySelectorAll("article")).toHaveLength(1);
    expect(start).not.toHaveBeenCalled();
    Array.from(host.querySelectorAll("button"))
      .find((el) => el.textContent === "Open")!
      .click();
    expect(mockInvoke).toHaveBeenCalledWith("open_report_document", {
      path: row.outputPath,
    });
  } finally {
    dispose();
    host.remove();
  }
});

it("round-trips revision fields without copying signatures or accepting truncated snapshots", () => {
  createRoot((dispose) => {
    try {
      const props = {
        files: [],
        fileInfoMap: new Map(),
        fileHashMap: new Map(),
        onClose: vi.fn(),
      };
      const original = useWizardState(props);
      original.setExecutiveSummary("case ".repeat(1300));
      original.setExaminerSignature("prior signature");
      original.setSelectedEvidence(new Set(["/case/one.ad1"]));
      const data = readRevision(JSON.stringify(revisionConfig(original)))!;
      const next = useWizardState(props);
      restoreRevision(next, data);
      expect(next.executiveSummary()).toBe(original.executiveSummary());
      expect(next.selectedEvidence()).toEqual(original.selectedEvidence());
      expect(next.metadata().report_number).not.toBe(
        original.metadata().report_number,
      );
      expect(next.examinerSignature()).not.toBe("prior signature");
      expect(readRevision('{"truncated":true}')).toBeUndefined();
    } finally {
      dispose();
    }
  });
});

it("opens all 500 findings from a saved project when the database has only a marker", async () => {
  const config = createRoot((dispose) => {
    const state = useWizardState({
      files: [],
      fileInfoMap: new Map(),
      fileHashMap: new Map(),
      onClose: vi.fn(),
    });
    state.setFindings(
      Array.from({ length: 500 }, (_, id) => ({
        id: String(id),
        title: "Exhibit " + id,
        severity: "Informational",
        category: "Bookmark",
        description: "Document review ".repeat(12),
        artifact_paths: ["/case/image.ad1::Text/" + id],
        timestamps: [],
        evidence_refs: [],
        analysis: "",
      })),
    );
    const result = revisionConfig(state);
    dispose();
    return result;
  });
  expect(config).toMatchObject({ projectOnly: true });
  const record = {
    id: "large",
    title: "Large examination",
    report_type: "detailed",
    format: "pdf",
    output_path: "/case/large.pdf",
    generated_at: "2026-01-01T00:00:00Z",
    generated_by: "Examiner",
    status: "completed",
    config,
  };
  mockInvoke.mockResolvedValueOnce([
    {
      id: record.id,
      title: record.title,
      format: record.format,
      generatedAt: record.generated_at,
      generatedBy: record.generated_by,
      outputPath: record.output_path,
      status: record.status,
      config: JSON.stringify({ projectOnly: true }),
    },
  ]);
  const host = document.createElement("div");
  document.body.appendChild(host);
  const start = vi.fn();
  const dispose = render(
    () => (
      <ReportHistory
        records={JSON.parse(JSON.stringify([record]))}
        onNew={start}
        onClose={vi.fn()}
        onFindings={vi.fn()}
        onProject={vi.fn()}
      />
    ),
    host,
  );
  try {
    await vi.waitFor(() =>
      expect(host.textContent).not.toContain("Loading report history"),
    );
    expect(host.querySelectorAll("article")).toHaveLength(1);
    Array.from(host.querySelectorAll("button"))
      .find((el) => el.textContent?.includes("Revise"))!
      .click();
    const draft = start.mock.calls[0][0];
    expect(draft.findings).toHaveLength(500);
    expect(draft.findings[499].artifact_paths).toEqual([
      "/case/image.ad1::Text/499",
    ]);
  } finally {
    dispose();
    host.remove();
  }
});

it("keeps interrupted outputs unconfirmed even with a stale issued record", async () => {
  const host = document.createElement("div");
  const row = {
    id: "interrupted", title: "Review", format: "pdf" as const,
    report_type: "detailed" as const, generated_at: "2026-01-01T00:00:00Z",
    generated_by: "Examiner", output_path: "/case/review.pdf", status: "completed" as const,
  };
  mockInvoke.mockResolvedValueOnce([{
    id: row.id, title: row.title, format: row.format, outputPath: row.output_path,
    generatedAt: row.generated_at, generatedBy: row.generated_by, status: "failed",
    error: "Publication interrupted. Output unconfirmed.",
  }]);
  const dispose = render(() => (
    <ReportHistory records={[row]} issued={row} onNew={vi.fn()}
      onClose={vi.fn()} onFindings={vi.fn()} onProject={vi.fn()} />
  ), host);
  try {
    await vi.waitFor(() => expect(host.textContent).toContain("Output unconfirmed"));
    expect(host.textContent).toContain(row.output_path);
    expect(host.textContent).not.toContain("Report saved");
    expect(host.querySelectorAll("article button")).toHaveLength(0);
  } finally {
    dispose();
  }
});
