import { createRoot, createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockInvoke } from "../../__tests__/setup";
import { useSearchIndex } from "../useSearchIndex";

vi.mock("../../utils/platform", () => ({ isTauri: true }));

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const original = { numDocs: 10, numSegments: 2 };
const copy = { numDocs: 0, numSegments: 0 };

function setup(initialPath: string | null) {
  const [scanningEvidence, setScanning] = createSignal(false);
  const [scanSucceeded, setSucceeded] = createSignal(true);
  const [discoveredFilePaths, setPaths] = createSignal(["/evidence/disk.E01"]);
  const [projectPath, setPath] = createSignal(initialPath);
  const [hasProject, setOpen] = createSignal(true);
  const { hook, dispose } = createRoot((dispose) => ({
    dispose,
    hook: useSearchIndex({
      hasProject,
      scanningEvidence,
      projectPath,
      discoveredFilePaths,
      scanSucceeded,
    }),
  }));
  return { hook, setPath, setOpen, setScanning, setSucceeded, setPaths, dispose };
}

describe("useSearchIndex project binding", () => {
  let disposeRoot: () => void;

  afterEach(async () => {
    disposeRoot();
    await tick();
  });

  it("pauses, resumes, stops and retries with full text preserved", async () => {
    let reject!: (e: string) => void;
    mockInvoke.mockImplementation(async (cmd) => {
      if (cmd === "search_open_index" || cmd === "search_get_stats") return original;
      if (cmd === "search_rebuild_index" && !reject) return new Promise((_, fail) => { reject = fail; });
    });
    const { hook, dispose } = setup("/case/control.cffx");
    disposeRoot = dispose;
    await tick();
    const task = hook.rebuildIndex(true);
    await hook.control("pause");
    expect(hook.paused()).toBe(true);
    await hook.control("resume");
    expect(hook.paused()).toBe(false);
    await hook.control("cancel");
    expect(hook.stopping()).toBe(true);
    expect(hook.indexing()).toBe(true);
    reject("Indexing cancelled");
    await task;
    expect(hook.indexError()).toContain("incomplete");
    expect(hook.stopping()).toBe(false);
    await hook.retry();
    expect(mockInvoke.mock.calls.filter(([cmd]) => cmd === "search_rebuild_index")).toHaveLength(2);
    expect(mockInvoke).toHaveBeenCalledWith("search_rebuild_index", {
      containerPaths: ["/evidence/disk.E01"], indexContent: true, progressId: expect.any(String),
    });
    expect(hook.indexError()).toBe("");
    expect(mockInvoke.mock.calls.filter(([name]) => name === "search_control_index")
      .map(([,args]) => args.action)).toEqual(["pause", "resume", "cancel"]);
  });

  it("bypasses a rejected selective upgrade on explicit retry", async () => {
    mockInvoke.mockImplementation(async (cmd) => {
      if (cmd === "search_index_all") throw "Inconsistent search records. Rebuild the search index.";
      if (cmd === "search_rebuild_index") return 10;
      return { ...original, contentRequested: true, coverage: { inventoryRecorded: false } };
    });
    const { hook, dispose } = setup("/case/old.cffx");
    disposeRoot = dispose;
    await tick();
    expect(hook.indexError()).toContain("Inconsistent search records");
    await hook.retry();
    expect(mockInvoke).toHaveBeenCalledWith("search_rebuild_index", {
      containerPaths: ["/evidence/disk.E01"], indexContent: true, progressId: expect.any(String),
    });
    expect(hook.indexError()).toBe("");
  });

  it("keeps the previous catalog after cancellation and rereads images on retry", async () => {
    const catalog = {
      ...original, contentRequested: false,
      coverage: { status: "metadata_only", inventoryRecorded: true, counts: { metadata_only: 10 } },
    };
    let attempts = 0;
    mockInvoke.mockImplementation(async (cmd) => {
      if (cmd === "search_index_all") return null;
      if (cmd === "search_rebuild_index" && ++attempts === 1) throw "Indexing cancelled";
      return attempts < 2 ? catalog : { ...original, contentRequested: true, contentIndexedDocs: 5 };
    });
    const { hook, dispose } = setup("/case/resume.cffx");
    disposeRoot = dispose;
    await tick();
    await hook.rebuildIndex(true);
    expect(hook.indexError()).toContain("previous search index is still available");
    expect(hook.stats()?.numDocs).toBe(10);
    await hook.retry();
    expect(attempts).toBe(2);
    expect(hook.indexError()).toBe("");
    expect(hook.stats()?.contentIndexedDocs).toBe(5);
  });

  it("keeps a pending index distinct from a completed search with no hits", async () => {
    let finish!: (stats: typeof original) => void;
    mockInvoke.mockImplementation(async command => {
      if (command === "search_open_index") return new Promise(resolve => { finish = resolve; });
    });
    const { hook, dispose } = setup("/case/large.cffx");
    disposeRoot = dispose;
    await tick();
    expect(hook.opening()).toBe(true);
    expect(hook.indexReady()).toBe(false);
    finish(original);
    await tick();
    expect(hook.opening()).toBe(false);
    expect(hook.indexReady()).toBe(true);
  });

  it("clears stale hits only after a successful empty scan", async () => {
    mockInvoke.mockImplementation(async command => {
      if (command === "search_open_index") return original;
      if (command === "search_get_stats") return copy;
    });
    const { hook, setScanning, setSucceeded, setPaths, dispose } = setup("/case/empty.cffx");
    disposeRoot = dispose;
    setPaths([]);
    await tick();
    setScanning(true);
    setSucceeded(false);
    setScanning(false);
    await tick();
    expect(mockInvoke.mock.calls.map(([name]) => name)).toEqual(["search_open_index"]);
    setScanning(true);
    setSucceeded(true);
    setScanning(false);
    await tick();
    expect(mockInvoke).toHaveBeenCalledWith("search_index_all", { containerPaths: [], indexContent: false, progressId: expect.any(String) });
    expect(hook.stats()?.numDocs).toBe(0);
  });

  it("updates metadata counts after a partial build and same-path segment recovery", async () => {
    let missing = true;
    mockInvoke.mockImplementation(async command => {
      if (command === "search_open_index") return original;
      if (command === "search_index_all" && missing) throw "Partial index. Missing segment 2";
      if (command === "search_get_stats") return missing ? copy : original;
    });
    const { hook, setScanning, dispose } = setup("/case/segments.cffx");
    disposeRoot = dispose;
    await tick();
    expect(hook.stats()?.numDocs).toBe(0);
    expect(hook.indexError()).toContain("Missing segment 2");
    setScanning(true);
    missing = false;
    setScanning(false);
    await tick();
    expect(hook.stats()?.numDocs).toBe(10);
    expect(hook.indexError()).toBe("");
  });

  it("retries the same path after a segment returns and clears the partial-index warning", async () => {
    let missing = true;
    mockInvoke.mockImplementation(async command => {
      if (command === "search_open_index") return original;
      if (command === "search_get_stats") return { ...original, contentIndexedDocs: missing ? 0 : 4 };
      if (command === "search_rebuild_index" && missing) throw "Partial index. Missing segment 2";
    });
    const { hook, setScanning, dispose } = setup("/case/rescan.cffx");
    disposeRoot = dispose;
    await tick();
    await hook.rebuildIndex(true);
    expect(hook.indexError()).toContain("Missing segment 2");
    expect(hook.indexing()).toBe(false);
    setScanning(true);
    missing = false;
    setScanning(false);
    await tick();
    expect(mockInvoke).toHaveBeenCalledWith("search_index_all", {
      containerPaths: ["/evidence/disk.E01"], indexContent: true, progressId: expect.any(String),
    });
    expect(hook.indexError()).toBe("");
    expect(hook.stats()?.contentIndexedDocs).toBe(4);
    await hook.rebuildIndex(true);
    expect(hook.indexing()).toBe(false);
  });

  it("retains content indexing on reopen and refreshes stats without a progress event", async () => {
    mockInvoke.mockImplementation(async (command) => {
      if (command === "search_open_index") return { ...original, contentIndexedDocs: 2 };
      if (command === "search_get_stats") return { ...original, contentIndexedDocs: 4 };
    });
    const { hook, dispose } = setup("/case/content.cffx");
    disposeRoot = dispose;
    await tick();
    expect(mockInvoke).toHaveBeenCalledWith("search_index_all", {
      containerPaths: ["/evidence/disk.E01"], indexContent: true, progressId: expect.any(String),
    });
    expect(hook.indexing()).toBe(false);
    expect(hook.stats()?.contentIndexedDocs).toBe(4);
  });

  it("reuses the recorded extraction mode without re-reading stats when no file yielded text", async () => {
    const emptyText = { ...original, contentRequested: true, contentIndexedDocs: 0 };
    mockInvoke.mockImplementation(async command => {
      if (command === "search_open_index") return emptyText;
      if (command === "search_index_all") return null;
    });
    const { hook, setScanning, dispose } = setup("/case/zero-text.cffx");
    disposeRoot = dispose;
    await tick();
    setScanning(true);
    setScanning(false);
    await tick();
    expect(mockInvoke.mock.calls.map(([name]) => name)).toEqual([
      "search_open_index", "search_index_all", "search_index_all",
    ]);
    expect(mockInvoke).toHaveBeenLastCalledWith("search_index_all", {
      containerPaths: ["/evidence/disk.E01"], indexContent: true, progressId: expect.any(String),
    });
    expect(hook.stats()).toEqual(emptyText);
    expect(hook.indexing()).toBe(false);
  });

  it("refreshes metadata after the same number of files was replaced", async () => {
    mockInvoke.mockImplementation(async command => {
      if (command === "search_open_index") return original;
      if (command === "search_index_all") return original.numDocs;
      if (command === "search_get_stats") return { ...original, totalIndexedBytes: 5678 };
    });
    const { hook, dispose } = setup("/case/replaced.cffx");
    disposeRoot = dispose;
    await tick();
    expect(hook.stats()?.totalIndexedBytes).toBe(5678);
  });

  it("displays a changed-segment warning and refreshes the newly committed metadata", async () => {
    const warning = "Evidence changed during indexing. Rescan the evidence and rebuild the index.";
    mockInvoke.mockImplementation(async command => {
      if (command === "search_open_index") return original;
      if (command === "search_index_all") throw warning;
      if (command === "search_get_stats") return copy;
    });
    const { hook, dispose } = setup("/case/changed.cffx");
    disposeRoot = dispose;
    await tick();
    expect(hook.indexError()).toBe(warning);
    expect(hook.stats()?.numDocs).toBe(0);
  });

  it("keeps cached read errors visible and bypasses cache on explicit retry", async () => {
    mockInvoke.mockImplementation(async command => {
      if (command === "search_open_index") return {
        ...original, contentRequested: true, contentIndexedDocs: 0,
        coverage: { status: "partial", counts: { unreadable: 2 } },
      };
      if (command === "search_index_all") return null;
      if (command === "search_rebuild_index") return original.numDocs;
      if (command === "search_get_stats") return { ...original, contentIndexedDocs: 2 };
    });
    const { hook, dispose } = setup("/case/unreadable.cffx");
    disposeRoot = dispose;
    await tick();
    expect(hook.indexError()).toContain("2 entries");
    expect(mockInvoke).not.toHaveBeenCalledWith("search_get_stats");
    await hook.retry();
    expect(mockInvoke).toHaveBeenCalledWith("search_rebuild_index", {
      containerPaths: ["/evidence/disk.E01"], indexContent: true, progressId: expect.any(String),
    });
    expect(hook.indexError()).toBe("");
    expect(hook.stats()?.contentIndexedDocs).toBe(2);
  });

  it("rebinds on Save As and indexes the same files at the new path", async () => {
    mockInvoke.mockImplementation(async (command, args) => {
      if (command === "search_open_index") {
        return args.ffxdbPath === "/case/original.ffxdb" ? original : copy;
      }
    });
    const { hook, setPath, dispose } = setup(null);
    disposeRoot = dispose;
    setPath("/case/original.cffx");
    await tick();
    expect(hook.stats()).toEqual(original);
    setPath("/case/copy.CFFX");
    expect(hook.indexReady()).toBe(false);
    expect(hook.indexing()).toBe(false);
    expect(hook.stats()).toBeNull();
    await tick();
    expect(hook.stats()).toEqual(copy);
    const index = ["search_index_all", { containerPaths: ["/evidence/disk.E01"], indexContent: false, progressId: expect.any(String) }];
    expect(mockInvoke.mock.calls).toEqual([
      ["search_open_index", { ffxdbPath: "/case/original.ffxdb" }],
      index,
      ["search_close_index"],
      ["search_open_index", { ffxdbPath: "/case/copy.ffxdb" }],
      index,
    ]);
  });

  it("ignores late statistics from the previous project", async () => {
    let finishStats!: (stats: typeof original) => void;
    mockInvoke.mockImplementation(async (command) => {
      if (command === "search_open_index") return copy;
      if (command === "search_get_stats") {
        return new Promise(resolve => { finishStats = resolve; });
      }
    });
    const { hook, setPath, dispose } = setup("/case/a.cffx");
    disposeRoot = dispose;
    await tick();
    const pending = hook.refreshStats();
    setPath("/case/b.cffx");
    await tick();
    finishStats(original);
    await pending;
    expect(hook.stats()).toEqual(copy);
  });

  it("closes a late open before binding the latest path and skips superseded projects", async () => {
    let finishOpen!: (stats: typeof original) => void;
    mockInvoke.mockImplementationOnce(() => new Promise(resolve => { finishOpen = resolve; }));
    mockInvoke.mockImplementation(async (command) => command === "search_open_index" ? copy : undefined);
    const { hook, setPath, setOpen, dispose } = setup("/case/a.cffx");
    disposeRoot = dispose;
    await tick();
    setOpen(false);
    setPath("/case/b.cffx");
    setOpen(true);
    setPath("/case/c.cffx");
    await tick();
    expect(mockInvoke).toHaveBeenCalledTimes(1);
    finishOpen(original);
    await tick();
    expect(mockInvoke.mock.calls.map(([name]) => name)).toEqual([
      "search_open_index", "search_close_index", "search_open_index", "search_index_all",
    ]);
    expect(mockInvoke.mock.calls[2][1]).toEqual({ ffxdbPath: "/case/c.ffxdb" });
    expect(hook.stats()).toEqual(copy);
    setOpen(false);
    await tick();
    expect(mockInvoke).toHaveBeenLastCalledWith("search_close_index");
    expect(hook.indexReady()).toBe(false);
    expect(hook.stats()).toBeNull();
  });
});
