import { createRoot } from "solid-js";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { save } from "@tauri-apps/plugin-dialog";
import { mockInvoke } from "../../../../__tests__/setup";
import { useWizardActions } from "../useWizardActions";
import { useWizardState } from "../useWizardState";
import { dbSync } from "../../../../hooks/project/useProjectDbSync";
import type { COCItem, ReportType } from "../../types";
import { readRevision } from "../revision";

vi.mock("../../../../utils/platform", async original => ({
  ...(await original<typeof import("../../../../utils/platform")>()),
  isTauri: true,
}));
vi.mock("../../../../hooks/project/useProjectDbSync", () => ({ dbSync: { insertReport: vi.fn() } }));
vi.mock("../../../../report/api", async original => ({
  ...(await original<typeof import("../../../../report/api")>()),
  extractReportEvidenceFromProjectDb: vi.fn(async () => ({
    evidenceItems: [], hashRecords: [], hashAlgorithmSummaries: [], verificationResultSummaries: [],
    artifacts: [], artifactSummaries: [], artifactCategories: [], artifactEvidenceSummaries: [],
    artifactExtractorSummaries: [], sourceAnalyses: [], sourceAnalysisSummaries: [],
    sourceAnalysisCategorySummaries: [], annotations: [],
  })),
}));

const timestamp = "2026-04-01T03:04:05-07:00";
const path = "/case/drive.E01";
const item: COCItem = {
  id: "ledger-4", coc_number: "C4", evidence_id: "Physical-4", case_number: "CASE-001",
  description: "Disk", item_type: "ForensicImage", condition: "", source: path,
  acquisition_date: "", entered_custody_date: timestamp, submitted_by: "AA", received_by: "BB",
  intake_hashes: [{ item: "Physical-4", algorithm: "MD5", value: "a".repeat(32), computed_at: timestamp }],
  transfers: [{ id: "tx-1", timestamp, released_by: "AA", received_by: "BB", purpose: "Analysis" }],
};
const fail = new Set<string>();
const dispose: (() => void)[] = [];
beforeEach(() => {
  vi.stubGlobal("__APP_VERSION__", "test");
  mockInvoke.mockImplementation(async (cmd: string, args?: { outputPath: string }) => {
    if (fail.has(cmd)) throw new Error("Failed <b>operation</b>");
    if (cmd === "get_output_formats") return [
      { format: "Pdf", name: "PDF", extension: "pdf", supported: true },
      { format: "Docx", name: "Word", extension: "docx", supported: true },
      { format: "Typst", name: "Typst", extension: "typ", supported: false },
    ];
    if (cmd === "generate_report" || cmd === "write_report_package") return args?.outputPath;
    return [];
  });
  vi.mocked(save).mockResolvedValue("/out/report.pdf");
});
afterEach(() => {
  dispose.splice(0).forEach(close => close());
  fail.clear();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

async function wizard(initialReportType: ReportType = "forensic_examination") {
  const root = createRoot(close => {
    dispose.push(close);
    const props = {
      files: [{ filename: "drive.E01", container_type: "E01", path, size: 100 }],
      fileInfoMap: new Map(), fileHashMap: new Map(), caseNumber: "CASE-001",
      projectExaminer: "Examiner", initialReportType, onClose: vi.fn(), onGenerated: vi.fn(),
    };
    const state = useWizardState(props);
    return { state, actions: useWizardActions(state, props), props };
  });
  await vi.waitFor(() => expect(root.state.outputFormats().length).toBe(3));
  await Promise.resolve();
  return root;
}

it("freezes the native format, identity, section visibility and revision before the save dialog", async () => {
  const { state, actions, props } = await wizard();
  state.setSelectedFormat("Docx");
  state.setExaminer({ name: "Current", certifications: [] });
  state.setConclusions("Exclude");
  state.setEvidenceAnnotations(new Map([[path, { type: "SSD", notes: "Damaged housing" }]]));
  state.setChainOfCustody([{ timestamp, action: "Stored", handler: "BB", source_path: path }]);
  state.setEnabledSections(s => ({ ...s, chainOfCustody: false, conclusions: false }));
  vi.mocked(save).mockImplementationOnce(async () => {
    state.setSelectedFormat("Pdf");
    state.setExaminer({ name: "Later", certifications: [] });
    return "/out/report.docx";
  });
  await actions.exportReport();
  expect(state.exportError()).toBeNull();
  expect(mockInvoke).toHaveBeenCalledWith("generate_report", expect.objectContaining({
    format: "Docx", outputPath: "/out/report.docx", report: expect.objectContaining({
      metadata: expect.objectContaining({ generated_by: "Current via CORE-FFX" }),
      evidence_items: [expect.objectContaining({ evidence_type: "SSD", notes: expect.stringContaining("Damaged housing") })],
      chain_of_custody: [], examiner: expect.objectContaining({ name: "Current" }),
    }),
  }));
  const [output, format, record] = props.onGenerated.mock.calls[0];
  expect([output, format, record.format, record.generated_by]).toEqual(["/out/report.docx", "Docx", "docx", "Current"]);
  expect(readRevision(record.config)?.selectedFormat).toBe("Docx");
  expect(readRevision(record.config)?.evidenceAnnotations).toEqual([[path, { type: "SSD", notes: "Damaged housing" }]]);
  expect(JSON.stringify(mockInvoke.mock.calls)).not.toContain("Exclude");
});

it("avoids publishing or tracking a cancelled save and rejects unsupported formats", async () => {
  const { state, actions, props } = await wizard();
  vi.mocked(save).mockResolvedValueOnce(null);
  await actions.exportReport();
  expect(dbSync.insertReport).not.toHaveBeenCalled();
  state.setSelectedFormat("Typst");
  await actions.exportReport();
  expect(state.exportError()).toContain("supported");
  expect(save).toHaveBeenCalledOnce();
  expect(props.onGenerated).not.toHaveBeenCalled();
  expect(props.onClose).not.toHaveBeenCalled();
});

it("uses the exclusive package writer and reports a refused destination without false success", async () => {
  const { state, actions, props } = await wizard();
  vi.mocked(save).mockResolvedValue("/out/report.json");
  fail.add("write_report_package");
  await actions.exportStandardPackage();
  expect(state.exportError()).toContain("Failed");
  expect(props.onGenerated).not.toHaveBeenCalled();
  expect(dbSync.insertReport).toHaveBeenCalledWith(expect.objectContaining({ status: "failed" }));
  fail.clear();
  await actions.exportStandardPackage();
  expect(props.onGenerated).toHaveBeenCalledOnce();
  expect(mockInvoke).toHaveBeenCalledWith("write_report_package", expect.objectContaining({ outputPath: "/out/report.json" }));
  expect(mockInvoke.mock.calls.some(([key]) => key === "write_text_file")).toBe(false);
});

it("keeps physical tags separate from image IDs and syncs the complete custody ledger before export", async () => {
  const { state, actions, props } = await wizard("chain_of_custody");
  state.setCocItems([item, { ...item, id: "void", status: "voided" }]);
  await actions.exportReport();
  expect(state.exportError()).toBeNull();
  const calls = mockInvoke.mock.calls.map(([key]) => key);
  const sync = calls.indexOf("project_db_sync_coc_items");
  expect(sync).toBeGreaterThanOrEqual(0);
  expect(calls.indexOf("generate_report")).toBeGreaterThan(sync);
  expect(mockInvoke.mock.calls[sync][1]).toMatchObject({
    performedBy: "Examiner", items: [{ item: { id: "ledger-4", evidenceId: "Physical-4" },
      transfers: [{ id: "tx-1", cocItemId: "ledger-4", timestamp, receivedBy: "BB" }] }],
  });
  expect(mockInvoke.mock.calls[calls.indexOf("generate_report")][1]).toMatchObject({
    report: { coc_items: [{ evidence_id: "Physical-4", source_evidence_id: "EV001",
      intake_hashes: [{ item_reference: "Physical-4", timestamp }] }] },
  });
  expect(props.onGenerated).toHaveBeenCalledOnce();
});

it.each(["project_db_get_coc_items", "project_db_get_all_coc_transfers", "project_db_sync_coc_items"])(
  "fails closed on %s and never publishes an unsaved ledger",
  async command => {
    fail.add(command);
    const { state, actions, props } = await wizard("chain_of_custody");
    state.setCocItems([item]);
    await actions.exportReport();
    expect(state.exportError()).toContain("Failed");
    expect(props.onGenerated).not.toHaveBeenCalled();
    expect(mockInvoke.mock.calls.some(([cmd]) => cmd === "generate_report")).toBe(false);
    expect(dbSync.insertReport).not.toHaveBeenCalledWith(expect.objectContaining({ status: "completed" }));
  },
);

it("escapes failed preview messages and rejects incomplete handoffs before writing", async () => {
  const { state, actions, props } = await wizard("chain_of_custody");
  state.setCocItems([item]);
  fail.add("preview_report");
  await actions.generatePreview();
  expect(state.previewHtml()).toContain("&lt;b&gt;");
  state.setCocItems([{ ...item, transfers: [{ ...item.transfers[0], received_by: "" }] }]);
  await actions.exportReport();
  expect(state.exportError()).toContain("both parties");
  expect(save).not.toHaveBeenCalled();
  expect(props.onGenerated).not.toHaveBeenCalled();
});

it("reports saved custody data separately when native publication fails", async () => {
  const { state, actions, props } = await wizard("chain_of_custody");
  state.setCocItems([item]);
  fail.add("generate_report");
  await actions.exportReport();
  expect(state.exportError()).toContain("Custody records were saved.");
  expect(dbSync.insertReport).toHaveBeenCalledWith(expect.objectContaining({ status: "failed" }));
  expect(props.onGenerated).not.toHaveBeenCalled();
  expect(props.onClose).not.toHaveBeenCalled();
});

it("does not claim success for a mismatched writer acknowledgement or stale selection", async () => {
  const { state, actions, props } = await wizard();
  mockInvoke.mockImplementation(async (key: string) => key === "generate_report" ? "/out/unexpected.pdf" : []);
  await actions.exportReport();
  expect(state.exportError()).toContain("chosen output path");
  state.setSelectedEvidence(new Set(["/outside/drive.E01"]));
  await actions.exportReport();
  expect(state.exportError()).toContain("selection is stale");
  expect(save).toHaveBeenCalledOnce();
  expect(props.onGenerated).not.toHaveBeenCalled();
});

it("ignores a preview that completes after a newer revision", async () => {
  const { actions, state } = await wizard();
  let finish!: (html: string) => void;
  mockInvoke.mockReturnValueOnce(new Promise<string>(resolve => { finish = resolve; }))
    .mockResolvedValueOnce("<p>Updated</p>");
  const previous = actions.generatePreview();
  state.setExaminer({ name: "Updated", certifications: [] });
  await actions.generatePreview();
  finish("<p>Previous</p>");
  await previous;
  expect(state.previewHtml()).toBe("<p>Updated</p>");
  expect(state.previewLoading()).toBe(false);
});

it("rejects a custody lock without a time zone before exporting portable JSON", async () => {
  const { state, actions } = await wizard("chain_of_custody");
  state.setCocItems([{ ...item, status: "locked", locked_at: "2026-04-14T10:06:00", locked_by: "Examiner" }]);
  await actions.exportStandardPackage();
  expect(state.exportError()).toContain("Custody lock");
  expect(save).not.toHaveBeenCalled();
});
