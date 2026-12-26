import { describe, expect, it, vi } from "vitest";
import { useAppHandlers } from "../useAppHandlers";

const { mockInvoke } = vi.hoisted(() => ({
  mockInvoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: mockInvoke,
}));

vi.mock("../../utils/platform", () => ({
  isTauri: false,
}));

vi.mock("@/features/projects/state/useProjectDbSync", () => ({
  dbSync: {
    upsertProcessedDatabase: vi.fn(),
  },
}));

function createDeps() {
  return {
    processedDbManager: {
      addDatabases: vi.fn(),
      selectedDatabase: vi.fn(() => null),
      selectDatabase: vi.fn(),
    },
    fileManager: {
      setScanDir: vi.fn(),
    },
    hashManager: {
      hashSelectedFiles: vi.fn(),
      hashAllFiles: vi.fn(),
    },
    projectManager: {
      hasProject: vi.fn(() => true),
    },
    centerPaneTabs: {
      openExportTab: vi.fn(),
      openEvidenceCollection: vi.fn(),
    },
    toast: {
      success: vi.fn(),
      error: vi.fn(),
      info: vi.fn(),
    },
    setLeftPanelTab: vi.fn(),
    setLeftCollapsed: vi.fn(),
    handleScanEvidence: vi.fn(),
    onBookmarkActive: vi.fn(),
    setShowSearchPanel: vi.fn(),
    setShowReportWizard: vi.fn(),
    setShowSettingsPanel: vi.fn(),
    setShowCommandPalette: vi.fn(),
    setShowDedupPanel: vi.fn(),
  };
}

describe("useAppHandlers browser runtime guards", () => {
  it("routes the workspace bookmark command to the active entry", () => {
    const deps = createDeps();
    const handlers = useAppHandlers(deps as any);
    handlers.handleQuickAction({ id: "bookmark", command: "bookmark_add", icon: "bookmark", name: "Add Bookmark", shortcut: "Ctrl+B" });
    expect(deps.onBookmarkActive).toHaveBeenCalledOnce();
    expect(deps.toast.info).not.toHaveBeenCalled();
  });

  it("does not scan processed database locations outside Tauri", async () => {
    const deps = createDeps();
    const handlers = useAppHandlers(deps as any);

    await handlers.handleLocationSelect("/case/processed", "processed");

    expect(mockInvoke).not.toHaveBeenCalled();
    expect(deps.processedDbManager.addDatabases).not.toHaveBeenCalled();
    expect(deps.handleScanEvidence).not.toHaveBeenCalled();
    expect(deps.toast.error).toHaveBeenCalledWith(
      "Scan Unavailable",
      "Processed database scanning is available in the desktop app.",
    );
  });

  it("still routes evidence locations to the evidence scanner", async () => {
    const deps = createDeps();
    const handlers = useAppHandlers(deps as any);

    await handlers.handleLocationSelect("/case/evidence", "evidence");

    expect(deps.fileManager.setScanDir).toHaveBeenCalledWith("/case/evidence");
    expect(deps.handleScanEvidence).toHaveBeenCalledTimes(1);
    expect(mockInvoke).not.toHaveBeenCalled();
  });
});

it("routes Verify to the selected image and all only when selection is empty", () => {
  const deps = createDeps();
  const selected = new Set(["two"]);
  Object.assign(deps.fileManager,{selectedFiles:()=>selected,discoveredFiles:()=>["one","two","three"]});
  const handlers = useAppHandlers(deps as any);
  const verify = { id:"verify", name:"Verify", icon:"verify", command:"verify_hashes", shortcut:null };
  handlers.handleQuickAction(verify);
  expect(deps.hashManager.hashSelectedFiles).toHaveBeenCalledOnce();
  expect(deps.hashManager.hashAllFiles).not.toHaveBeenCalled();
  selected.clear();
  handlers.handleQuickAction(verify);
  expect(deps.hashManager.hashAllFiles).toHaveBeenCalledOnce();
  deps.projectManager.hasProject.mockReturnValue(false);
  handlers.commands.hash_all.run();
  expect(deps.hashManager.hashAllFiles).toHaveBeenCalledOnce();
  expect(deps.toast.info).toHaveBeenCalledWith("Verify all evidence","Open a project first");
});
