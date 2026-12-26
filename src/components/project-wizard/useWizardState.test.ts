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

function createSetup() {
  const [open, setOpen] = createSignal(true);
  const onComplete = vi.fn();
  return createRoot(dispose => ({
    state: useWizardState({
      projectRoot: "", get isOpen() { return open(); },
      onClose: () => setOpen(false), onComplete,
    }),
    setOpen, onComplete, dispose,
  }));
}

it("requires an existing absolute working folder and only reads paths during discovery", async () => {
  const { state, dispose } = createSetup();
  try {
    await state.useProjectRoot("local");
    expect(state.error()).toMatch(/full path/);
    expect(mockInvoke).not.toHaveBeenCalled();
    mockInvoke.mockImplementation(async (command, args) => {
      if (command === "path_is_directory") return args.path === "/Project 42";
      if (command === "path_exists") return false;
      return [];
    });
    await state.useProjectRoot("/missing");
    expect(state.error()).toMatch(/unavailable/);
    expect(state.step()).toBe(-1);
    await state.useProjectRoot("/Project 42");
    expect(state.step()).toBe(1);
    expect(state.projectName()).toBe("Project 42");
    expect(state.effectiveProjectRoot()).toBe("/Project 42");
    expect(mockInvoke).not.toHaveBeenCalledWith("check_path_writable", expect.anything());
    expect(mockInvoke).not.toHaveBeenCalledWith("create_folders_from_template", expect.anything());
  } finally { dispose(); }
});

it("scans typed evidence before review and hashes only the approved folder", async () => {
  const { state, dispose, onComplete } = createSetup();
  try {
    mockInvoke.mockResolvedValueOnce(["/prior/A.E01"]);
    await state.discoverEvidence("/prior");
    state.setEvidencePath("/evidence");
    expect(state.needsEvidenceScan()).toBe(true);
    expect(state.discoveredEvidence()).toEqual([]);
    mockInvoke.mockResolvedValueOnce(["/evidence/B.E01"]);
    state.handleContinue();
    expect(mockInvoke).toHaveBeenLastCalledWith("discover_evidence_files", { dirPath: "/evidence", recursive: true });
    await vi.waitFor(() => expect(state.needsEvidenceScan()).toBe(false));
    expect(onComplete).not.toHaveBeenCalled();
    const hashes = [{ algorithm: "SHA-256", value: "a".repeat(64) }];
    mockInvoke.mockResolvedValueOnce(hashes);
    state.handleContinue();
    await vi.waitFor(() => expect(onComplete).toHaveBeenCalledTimes(1));
    expect(mockInvoke).toHaveBeenLastCalledWith("get_stored_hashes_only", { inputPath: "/evidence/B.E01" });
    expect(onComplete).toHaveBeenCalledWith(expect.objectContaining({
      evidencePath: "/evidence",
      discoveredEvidence: ["/evidence/B.E01"],
      loadedStoredHashes: new Map([["/evidence/B.E01", hashes]]),
    }));
  } finally { dispose(); }
});

it.each(["ok", "failure", "close"])("ignores a stale evidence scan after changing away and back (%s)", async action => {
  const { state, dispose, setOpen, onComplete } = createSetup();
  try {
    let resolve!: (files: string[]) => void;
    let reject!: (error: Error) => void;
    mockInvoke.mockReturnValueOnce(new Promise<string[]>((done, fail) => { resolve = done; reject = fail; }));
    const old = state.discoverEvidence("/vault");
    state.handleContinue();
    expect(onComplete).not.toHaveBeenCalled();
    expect(state.scanning()).toBe(true);
    if (action === "close") { setOpen(false); setOpen(true); }
    else state.setEvidencePath("/other");
    state.setEvidencePath("/vault");
    mockInvoke.mockResolvedValueOnce(["/vault/current.E01"]);
    await state.discoverEvidence("/vault");
    if (action === "failure") reject(new Error("stale"));
    else resolve(["/vault/old.E01"]);
    await expect(old).resolves.toEqual([]);
    expect(state.error()).toBeNull();
    expect(state.discoveredEvidence()).toEqual(["/vault/current.E01"]);
    expect(state.scanning()).toBe(false);
  } finally { dispose(); }
});

it("keeps an unreadable or empty folder distinct from an explicit choice to create without evidence", async () => {
  const { state, dispose, onComplete } = createSetup();
  try {
    mockInvoke.mockRejectedValueOnce(new Error("denied"));
    await state.discoverEvidence("/restricted");
    expect(state.error()).toMatch(/denied/);
    expect(state.needsEvidenceScan()).toBe(true);
    mockInvoke.mockResolvedValueOnce([]);
    await state.discoverEvidence("/empty");
    state.handleContinue();
    expect(state.error()).toMatch(/No evidence/);
    expect(onComplete).not.toHaveBeenCalled();
    state.handleSkip();
    expect(onComplete).toHaveBeenCalledWith(expect.objectContaining({ skipEvidenceScan: true, discoveredEvidence: [] }));
  } finally { dispose(); }
});

it("does not attach processed data from a previous folder after a delayed reply", async () => {
  const { state, dispose, onComplete } = createSetup();
  try {
    let finish!: (result: unknown[]) => void;
    mockInvoke.mockReturnValueOnce(new Promise<unknown[]>(resolve => { finish = resolve; }));
    const pending = state.discoverDatabases("/old");
    state.setProcessedDbPath("/new");
    expect(state.databaseCount()).toBe(0);
    mockInvoke.mockResolvedValueOnce([{ path: "/new/example" }]);
    await state.discoverDatabases("/new");
    finish([{ path: "/old/prior" }]);
    await pending;
    state.handleSkip();
    expect(onComplete).toHaveBeenCalledWith(expect.objectContaining({
      processedDbPath: "/new", discoveredDatabases: [{ path: "/new/example" }],
    }));
    state.setProcessedDbPath("/other");
    expect(state.discoveredDatabases()).toEqual([]);
  } finally { dispose(); }
});

it("drops delayed root discovery after closing and opening a different project", async () => {
  const { state, dispose, setOpen } = createSetup();
  try {
    let finish!: (result: boolean) => void;
    mockInvoke.mockResolvedValueOnce(true);
    mockInvoke.mockReturnValueOnce(new Promise<boolean>(resolve => { finish = resolve; }));
    const pending = state.useProjectRoot("/old");
    await vi.waitFor(() => expect(state.scanning()).toBe(true));
    setOpen(false);
    setOpen(true);
    mockInvoke.mockImplementation(async (command, args) => {
      if (command === "path_is_directory") return args.path === "/new/";
      if (command === "path_exists") return false;
      if (command === "discover_evidence_files") return ["/new/image.E01"];
      return [];
    });
    await state.useProjectRoot("/new/");
    finish(false);
    await pending;
    expect(state.projectName()).toBe("new");
    expect(state.step()).toBe(1);
    expect(state.discoveredEvidence()).toEqual(["/new/image.E01"]);
    expect(state.scanning()).toBe(false);
  } finally { dispose(); }
});

it("ignores old case-document results after editing a folder or reopening the wizard", async () => {
  const { state, setOpen, dispose } = createSetup();
  try {
    let finish!: (rows: unknown[]) => void;
    mockInvoke.mockReturnValueOnce(new Promise<unknown[]>(resolve => { finish = resolve; }));
    const pending = state.discoverCaseDocuments("/old");
    expect(state.scanning()).toBe(true);
    setOpen(false);
    expect(state.scanning()).toBe(false);
    setOpen(true);
    mockInvoke.mockResolvedValueOnce([{ path: "/new/notes.txt" }]);
    await state.discoverCaseDocuments("/new");
    expect(state.discoveredCaseDocCount()).toBe(1);
    finish([{ path: "/old/a" }, { path: "/old/b" }]);
    await pending;
    expect(state.caseDocumentsPath()).toBe("/new");
    expect(state.discoveredCaseDocCount()).toBe(1);
    state.setCaseDocumentsPath("/replacement");
    expect(state.discoveredCaseDocCount()).toBe(0);
  } finally { dispose(); }
});
