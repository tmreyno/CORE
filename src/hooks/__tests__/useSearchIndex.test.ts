import { createRoot, createSignal } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockInvoke } from "../../__tests__/setup";
import { useSearchIndex } from "../useSearchIndex";

vi.mock("../../utils/platform", () => ({ isTauri: true }));

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const original = { numDocs: 10, numSegments: 2 };
const copy = { numDocs: 0, numSegments: 0 };

function setup(initialPath: string | null) {
  const [projectPath, setPath] = createSignal(initialPath);
  const [hasProject, setOpen] = createSignal(true);
  const { hook, dispose } = createRoot((dispose) => ({
    dispose,
    hook: useSearchIndex({
      hasProject,
      projectPath,
      discoveredFilePaths: () => ["/evidence/disk.E01"],
    }),
  }));
  return { hook, setPath, setOpen, dispose };
}

describe("useSearchIndex project binding", () => {
  let disposeRoot: () => void;

  afterEach(async () => {
    disposeRoot();
    await tick();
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
      containerPaths: ["/evidence/disk.E01"], indexContent: true,
    });
    expect(hook.indexing()).toBe(false);
    expect(hook.stats()?.contentIndexedDocs).toBe(4);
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
    const index = ["search_index_all", { containerPaths: ["/evidence/disk.E01"], indexContent: false }];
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
