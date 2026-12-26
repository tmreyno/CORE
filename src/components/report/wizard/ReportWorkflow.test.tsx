import { render } from "solid-js/web";
import { it, expect, vi } from "vitest";
import { save } from "@tauri-apps/plugin-dialog";
import { mockInvoke } from "../../../__tests__/setup";
import { ReportWizard } from "./ReportWizard";
import { readRevision } from "./revision";

vi.mock("../../../utils/platform", async (original) => ({
  ...(await original<typeof import("../../../utils/platform")>()),
  isTauri: true,
}));

it("carries a plain bookmark through the examination wizard and records a reusable revision", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  vi.stubGlobal("__APP_VERSION__", "test");
  const onGenerated = vi.fn();
  const onClose = vi.fn();
  const target = "/case/disk.ad1::Text/notes.txt";
  mockInvoke.mockImplementation(async (cmd: string) => {
    if (cmd === "get_output_formats")
      return [
        { format: "Pdf", name: "PDF", extension: "pdf", supported: true },
      ];
    if (cmd === "generate_report") return "/case/output.pdf";
    if (cmd === "preview_report") return "<p>Test preview</p>";
    return [];
  });
  vi.mocked(save).mockResolvedValue("/case/output.pdf");
  const dispose = render(
    () => (
      <ReportWizard
        onClose={onClose}
        onGenerated={onGenerated}
        files={[]}
        fileInfoMap={new Map()}
        fileHashMap={new Map()}
        caseNumber="LAB-1"
        projectExaminer="Test Examiner"
        initialReportType="forensic_examination"
        bookmarks={[
          {
            id: "b",
            target_type: "file",
            target_path: target,
            name: "Review notes",
            created_by: "Test Examiner",
            created_at: new Date().toISOString(),
          },
        ]}
      />
    ),
    host,
  );
  try {
    const click = (name: string) => {
      const button = Array.from(host.querySelectorAll("button")).find((b) =>
        b.textContent?.trim().startsWith(name),
      );
      expect(button, name).toBeDefined();
      expect(button!.disabled, name).toBe(false);
      button!.click();
    };
    await Promise.resolve();
    click("Next");
    click("Next");
    click("Next");
    expect(host.textContent).toContain("0 of 1 included");
    click("Add to findings");
    expect(host.textContent).toContain("1 of 1 included");
    click("Next");
    click("Next");
    click("Export as PDF");
    await vi.waitFor(() => expect(onGenerated).toHaveBeenCalledOnce());
    const [, format, record] = onGenerated.mock.calls[0];
    expect(format).toBe("Pdf");
    expect(
      readRevision(JSON.stringify(record.config))?.findings[0].artifact_paths,
    ).toEqual([target]);
    expect(onClose).toHaveBeenCalledOnce();

    const revision = readRevision(JSON.stringify(record.config))!;
    const revised = document.createElement("div");
    const closeRevision = render(
      () => (
        <ReportWizard
          onClose={onClose}
          files={[]}
          fileInfoMap={new Map()}
          fileHashMap={new Map()}
          initialReportType={revision.reportType}
          revision={revision}
        />
      ),
      revised,
    );
    try {
      await vi.waitFor(() => {
        const values = Array.from(
          revised.querySelectorAll("input"),
          (input) => input.value,
        );
        expect(values).toContain(revision.metadata.report_number + "-rev");
        expect(values).toContain("LAB-1");
      });
    } finally {
      closeRevision();
    }
  } finally {
    dispose();
    host.remove();
    vi.unstubAllGlobals();
  }
});

it("explains the omitted project appendices when only one of three sources is selected", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  vi.stubGlobal("__APP_VERSION__", "test");
  mockInvoke.mockImplementation(async (cmd: string) => cmd === "preview_report" ? "<p>Test preview</p>" : []);
  const files = ["lean.ad1", "other.ad1", "pc.E01"].map(filename => ({
    filename, path: "/case/" + filename, size: 1024,
    container_type: filename.endsWith(".ad1") ? "AD1" : "E01",
  }));
  const dispose = render(() => (
    <ReportWizard
      onClose={vi.fn()} files={files}
      fileInfoMap={new Map()} fileHashMap={new Map()}
      caseNumber="LAB-1" projectExaminer="Test Examiner"
      initialReportType="forensic_examination"
    />
  ), host);
  const button = (name: string) => Array.from(host.querySelectorAll("button"))
    .find(b => b.textContent?.trim().startsWith(name))!;
  try {
    await Promise.resolve();
    button("Next").click();
    button("Next").click();
    button("Deselect All").click();
    Array.from(host.querySelectorAll("span")).find(s => s.textContent === "lean.ad1")!.click();
    expect(host.textContent).toContain("1 of 3 selected");
    button("Next").click();
    expect(button("Appendices").disabled).toBe(true);
    expect(button("Appendices").getAttribute("aria-pressed")).toBe("false");
    button("Next").click();
    expect(host.textContent).toContain("Project-wide appendices are omitted");
  } finally {
    dispose();
    host.remove();
    vi.unstubAllGlobals();
  }
});

it("keeps focus and edits the right finding across 500 entries", async () => {
  vi.stubGlobal("__APP_VERSION__", "test");
  const host = document.createElement("div");
  document.body.appendChild(host);
  const bookmarks = Array.from({ length: 500 }, (_, n) => ({
    id: String(n + 1),
    name: "Item " + (n + 1),
    notes: "Review",
    target_path: "/case/" + (n + 1),
    target_type: "file" as const,
    created_by: "Examiner",
    created_at: "2026-01-01T00:00:00Z",
  }));
  const dispose = render(
    () => (
      <ReportWizard
        files={[]}
        onClose={vi.fn()}
        caseNumber="LOAD"
        projectExaminer="Test Examiner"
        initialReportType="forensic_examination"
        fileInfoMap={new Map()}
        fileHashMap={new Map()}
        bookmarks={bookmarks}
      />
    ),
    host,
  );
  try {
    const click = (text: string) =>
      Array.from(host.querySelectorAll("button"))
        .find((b) => b.textContent?.trim().startsWith(text))!
        .click();
    await Promise.resolve();
    click("Next");
    click("Next");
    click("Next");
    const fields = () =>
      host.querySelectorAll<HTMLInputElement>(
        '[placeholder="Finding title..."]',
      );
    expect(fields()).toHaveLength(10);
    const range = host.querySelector<HTMLSelectElement>(
      '[aria-label="Findings range"]',
    )!;
    range.value = "49";
    range.dispatchEvent(new Event("change", { bubbles: true }));
    const last = fields()[9];
    expect(last.value).toBe("Item 500");
    last.focus();
    last.value = "Edited 500";
    last.dispatchEvent(new Event("input", { bubbles: true }));
    expect(document.activeElement).toBe(last);
    click("Previous findings");
    expect(fields()[9].value).toBe("Item 490");
    click("Next findings");
    expect(fields()[9].value).toBe("Edited 500");
    click("+ Add Finding");
    expect(fields()).toHaveLength(1);
    expect(range.value).toBe("50");
    click("Remove");
    expect(fields()[9].value).toBe("Edited 500");
    expect(range.value).toBe("49");
  } finally {
    dispose();
    host.remove();
    vi.unstubAllGlobals();
  }
});
