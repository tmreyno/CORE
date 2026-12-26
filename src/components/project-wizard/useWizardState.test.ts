import { createRoot, createSignal } from "solid-js";
import { expect, it, vi } from "vitest";
import { mockInvoke } from "../../__tests__/setup";
import { useWizardState } from "./useWizardState";

vi.mock("../../utils/platform", () => ({ isTauri: true }));

it.each(["skip", "close"])("ignores a late final read after wizard %s", async (action) => {
  const [open, setOpen] = createSignal(true);
  const onComplete = vi.fn();
  const { state, dispose } = createRoot(dispose => ({
    dispose,
    state: useWizardState({
      get isOpen() { return open(); },
      projectRoot: "",
      onComplete,
      onClose: () => setOpen(false),
    }),
  }));
  try {
    mockInvoke.mockResolvedValueOnce(["/case/Review.raw"]);
    await state.discoverEvidence("/case");
    let resolve!: () => void;
    const pending = new Promise<void>(done => { resolve = done; });
    mockInvoke.mockReturnValueOnce(pending);
    state.handleContinue();
    expect(state.step()).toBe(2);
    expect(onComplete).not.toHaveBeenCalled();
    if (action === "skip") state.cancelHashLoading();
    else setOpen(false);
    const expectedCalls = action === "skip" ? 1 : 0;
    expect(onComplete).toHaveBeenCalledTimes(expectedCalls);
    resolve();
    await pending;
    expect(onComplete).toHaveBeenCalledTimes(expectedCalls);
  } finally {
    dispose();
  }
});

it("limits document discovery to the configured case documents folder", async () => {
  const folder = "/cases/example/4.Case.Documents";
  mockInvoke.mockImplementation(async (command, args) => {
    if (command === "path_exists" || command === "path_is_directory") return args.path === folder;
    if (command === "find_case_documents") return [{ path: folder + "/Examiner_Notes.txt" }];
    return [];
  });
  const { state, dispose } = createRoot(dispose => ({
    dispose,
    state: useWizardState({
      isOpen: true,
      projectRoot: "/cases/example",
      onClose: vi.fn(),
      onComplete: vi.fn(),
    }),
  }));
  try {
    await vi.waitFor(() => expect(state.step()).toBe(1));
    expect(state.discoveredCaseDocCount()).toBe(1);
    expect(mockInvoke).toHaveBeenCalledWith("find_case_documents", { dirPath: folder, recursive: true });
    expect(mockInvoke).not.toHaveBeenCalledWith("discover_case_documents", expect.anything());
  } finally {
    dispose();
  }
});

it.each(["4.CaseDocs", "CaseDocs"])("prefers %s over the root and excludes acquisition logs on rescan", async name => {
  const root = "/cases/Visual setup 53";
  const documents = `${root}/${name}`;
  const folders = new Set(["1.Evidence", "2.Processed", "3.Exports.Results", "Documents", name]
    .map(folder => `${root}/${folder}`));
  const scans: string[] = [];
  mockInvoke.mockImplementation(async (command, args) => {
    if (command === "path_exists" || command === "path_is_directory") return folders.has(args.path);
    if (command === "find_case_documents") {
      scans.push(args.dirPath);
      const docs = [{ path: documents + "/Notes.txt" }, { path: documents + "/Example.pdf" }];
      if (args.dirPath === root) docs.push({ path: root + "/1.Evidence/lean.ad1.txt" });
      return docs;
    }
    return [];
  });
  const { state, dispose } = createRoot(dispose => ({
    dispose, state: useWizardState({ isOpen: true, projectRoot: root, onClose: vi.fn(), onComplete: vi.fn() }),
  }));
  try {
    await vi.waitFor(() => expect(state.step()).toBe(1));
    expect(state.caseDocumentsPath()).toBe(documents);
    expect(state.discoveredCaseDocCount()).toBe(2);
    state.setCaseDocumentsPath(root);
    await state.useRecommendedFolders();
    expect(state.caseDocumentsPath()).toBe(documents);
    expect(state.discoveredCaseDocCount()).toBe(2);
    expect(scans).toEqual([documents, documents]);
  } finally {
    dispose();
  }
});

it("keeps all assigned locations when creating without evidence", async () => {
  const onComplete=vi.fn();
  mockInvoke.mockResolvedValue([]);
  const {state,dispose}=createRoot(dispose=>({dispose,state:useWizardState({
    projectRoot:"/case",isOpen:true,onClose:vi.fn(),onComplete
  })}));
  try {
    await vi.waitFor(()=>expect(state.step()).toBe(1));
    state.setEvidencePath("/vault");
    state.setProcessedDbPath("/db");
    state.setCaseDocumentsPath("/docs");
    state.setExportsPath("/reports");
    state.handleSkip();
    expect(onComplete).toHaveBeenCalledWith(expect.objectContaining({
      evidencePath:"/vault",processedDbPath:"/db",caseDocumentsPath:"/docs",exportsPath:"/reports",
      skipEvidenceScan:true,discoveredEvidence:[],preserveLocations:true
    }));
  } finally {dispose();}
});
