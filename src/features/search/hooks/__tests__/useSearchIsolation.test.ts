import { batch, createRoot, createSignal } from "solid-js";
import { afterEach, expect, it, vi } from "vitest";
import { mockInvoke, mockListen } from "@/__tests__/setup";
import type { IndexProgress } from "../../api/search";
import { createSearchHandlers } from "@/app/hooks/useAppActions";
import { useSearchIndex } from "../useSearchIndex";

vi.mock("@/utils/platform", () => ({ isTauri: true }));

const tick = () => new Promise(resolve => setTimeout(resolve, 0));
const stats = { numDocs: 0, numSegments: 0 };
const nextIndex = { containerPaths: ["/B.E01"], indexContent: false, progressId: expect.any(String) };
let disposeRoot: (() => void) | undefined;
afterEach(async () => {
  disposeRoot?.();
  disposeRoot = undefined;
  await tick();
});

function setup() {
  const [projectId, setId] = createSignal("A");
  const [projectPath, setPath] = createSignal("/cases/A.cffx");
  const [discoveredFilePaths, publish] = createSignal(["/A.E01"]);
  const hook = createRoot(dispose => {
    disposeRoot = dispose;
    return useSearchIndex({ hasProject: () => true, projectId, projectPath, discoveredFilePaths });
  });
  const openB = (paths?: string[]) => batch(() => {
    setId("B");
    setPath("/cases/B.cffx");
    if (paths) publish(paths);
  });
  return { hook, publish, openB };
}

it("does not send the prior project's inventory to a newly opened index", async () => {
  mockInvoke.mockResolvedValue(stats);
  const state = setup();
  await tick();
  mockInvoke.mockClear();
  state.openB();
  await tick();
  expect(state.hook.queryBlocked()).toBe(true);
  expect(mockInvoke).not.toHaveBeenCalledWith("search_index_all", expect.anything());
  state.publish(nextIndex.containerPaths);
  await tick();
  expect(state.hook.queryBlocked()).toBe(false);
  expect(mockInvoke).toHaveBeenCalledWith("search_index_all", nextIndex);
});

it("blocks access to a previous native index after a failed close until a successful retry", async () => {
  let fail = true;
  mockInvoke.mockImplementation(async command => {
    if (command === "search_close_index" && fail) throw new Error("old index locked");
    return stats;
  });
  const state = setup();
  await tick();
  mockInvoke.mockClear();
  state.openB(nextIndex.containerPaths);
  await tick();
  expect(state.hook.queryBlocked()).toBe(true);
  expect(state.hook.indexReady()).toBe(false);
  expect(state.hook.indexError()).toContain("previous evidence index");
  expect(mockInvoke.mock.calls).toEqual([["search_close_index"]]);
  fail = false;
  await state.hook.retry();
  await tick();
  expect(state.hook.queryBlocked()).toBe(false);
  expect(state.hook.indexReady()).toBe(true);
  expect(mockInvoke).toHaveBeenLastCalledWith("search_index_all", nextIndex);
});

it("targets progress to each desktop window even with a shared inventory", async () => {
  const roots: (() => void)[] = [];
  const listeners = new Map<string, (event: {payload: Partial<IndexProgress>}) => void>();
  const jobs: { finish: () => void; progressId: string }[] = [];
  mockListen.mockImplementation(((name: string, callback: (event: {payload: Partial<IndexProgress>}) => void,
    options: {target: string}) => {
    expect(name).toBe("search-index-progress");
    listeners.set(options.target, callback);
    return Promise.resolve(() => listeners.delete(options.target));
  }) as unknown as typeof mockListen);
  mockInvoke.mockImplementation(async (cmd, args) => cmd === "search_index_all"
    ? new Promise<void>(finish => jobs.push({ finish, progressId: args.progressId })) : stats);
  const open = async (label: string) => {
    vi.stubGlobal("__TAURI_INTERNALS__", { metadata: { currentWindow: { label } } });
    const hook = createRoot(dispose => {
      roots.push(dispose);
      return useSearchIndex({ hasProject: () => true, projectId: () => label,
        projectPath: () => "/" + label + ".cffx", discoveredFilePaths: () => ["/shared.E01"] });
    });
    await tick();
    return hook;
  };
  try {
    const a = await open("A");
    const b = await open("B");
    expect([...listeners.keys()]).toEqual(["A", "B"]);
    listeners.get("A")!({payload:{progressId:jobs[0].progressId, containerPath:"/shared.E01", currentFile:"private-A"}});
    expect(a.indexProgress()?.currentFile).toBe("private-A");
    expect(b.indexProgress()).toBeNull();
    listeners.get("B")!({payload:{progressId:jobs[1].progressId, containerPath:"/shared.E01", currentFile:"private-B"}});
    expect(b.indexProgress()?.currentFile).toBe("private-B");
    expect(a.indexProgress()?.currentFile).toBe("private-A");
  } finally {
    jobs.forEach(job => job.finish());
    roots.forEach(dispose => dispose());
    vi.unstubAllGlobals();
  }
});

it("ignores progress outside an active job and from a detached case", async () => {
  let release!: () => void;
  mockInvoke.mockImplementation(async (cmd, args) => {
    if (cmd === "search_index_all" && args.containerPaths[0] === "/B.E01")
      return new Promise<void>(resolve => { release = resolve; });
    return stats;
  });
  const state = setup();
  const listener = () => (vi.mocked(mockListen).mock.lastCall as unknown as [string,
    (event: { payload: Partial<IndexProgress> }) => void])[1];
  await tick();
  const old = listener();
  state.openB(nextIndex.containerPaths);
  await tick();
  expect(state.hook.indexing()).toBe(true);
  const progressId = mockInvoke.mock.lastCall![1].progressId;
  old({payload:{progressId, containerPath:"/B.E01", currentFile:"old job on shared image"}});
  expect(state.hook.indexProgress()).toBeNull();
  listener()({payload:{progressId, containerPath:"/A.E01", currentFile:"foreign"}});
  expect(state.hook.indexProgress()).toBeNull();
  listener()({payload:{progressId, containerPath:"/B.E01", currentFile:"new job"}});
  expect(state.hook.indexProgress()?.currentFile).toBe("new job");
  release();
  await tick();
  listener()({payload:{progressId, containerPath:"/B.E01", currentFile:"late"}});
  expect(state.hook.indexProgress()?.currentFile).not.toBe("late");
});

it("rejects late same-image and aggregate progress delivered to the new listener", async () => {
  const jobs: { progressId?: string; finish: () => void }[] = [];
  mockInvoke.mockImplementation(async (cmd, args) => {
    if (cmd === "search_index_all" || cmd === "search_index_container" || cmd === "search_rebuild_index") {
      return new Promise<void>(finish => jobs.push({ progressId: args.progressId, finish }));
    }
    return stats;
  });
  const state = setup();
  await tick();
  state.openB(["/A.E01"]);
  await tick();
  const deliver = (progressId: string | undefined, containerPath: string) => {
    const callback = (mockListen.mock.lastCall as unknown as [string,
      (event: {payload: {progressId?: string; containerPath: string}}) => void])[1];
    callback({payload:{progressId, containerPath}});
  };
  try {
    expect(jobs).toHaveLength(2);
    for (const path of ["/A.E01", "", "Evidence"]) {
      deliver(jobs[0].progressId, path);
      expect(state.hook.indexProgress()).toBeNull();
      deliver(undefined, path);
      expect(state.hook.indexProgress()).toBeNull();
    }
    deliver(jobs[1].progressId, "Evidence");
    expect(state.hook.indexProgress()?.containerPath).toBe("Evidence");
    jobs[0].finish();
    jobs[1].finish();
    await tick();
    const single = state.hook.indexSingleContainer("/A.E01");
    await tick();
    deliver(jobs[1].progressId, "/A.E01");
    expect(state.hook.indexProgress()).toBeNull();
    deliver(jobs[2].progressId, "/A.E01");
    expect(state.hook.indexProgress()?.containerPath).toBe("/A.E01");
    jobs[2].finish();
    await single;
    const rebuild = state.hook.rebuildIndex();
    await tick();
    deliver(jobs[2].progressId, "");
    expect(state.hook.indexProgress()).toBeNull();
    deliver(jobs[3].progressId, "");
    expect(state.hook.indexProgress()?.containerPath).toBe("");
    jobs[3].finish();
    await rebuild;
    expect(new Set(jobs.map(j => j.progressId)).size).toBe(4);
    expect(jobs.every(j => !!j.progressId)).toBe(true);
  } finally {
    jobs.forEach(job => job.finish());
  }
});

function handlers() {
  const [session, switchSession] = createSignal("A");
  const manager = { project: () => ({ project_id: "same" }), currentSessionId: session, projectPath: () => "/same.cffx" };
  const { handleSearch } = createSearchHandlers({
    projectManager: manager as unknown as Parameters<typeof createSearchHandlers>[0]["projectManager"],
    fileManager: { discoveredFiles: () => [] } as unknown as Parameters<typeof createSearchHandlers>[0]["fileManager"],
  });
  return { handleSearch, switchSession };
}

it("never starts a records rebuild in the new session after a delayed evidence query", async () => {
  const { handleSearch, switchSession } = handlers();
  mockInvoke.mockImplementationOnce(async () => {
    switchSession("B");
    return { hits: [], totalHits: 0 };
  });
  const report = vi.fn();
  expect(await handleSearch("term", {}, undefined, { report })).toEqual([]);
  expect(mockInvoke).toHaveBeenCalledOnce();
  expect(report).not.toHaveBeenCalled();
});

it("does not forward the old query after a delayed project-records rebuild", async () => {
  const { handleSearch, switchSession } = handlers();
  mockInvoke.mockImplementationOnce(async () => { switchSession("B"); });
  expect(await handleSearch("term", {source:"records"})).toEqual([]);
  expect(mockInvoke).toHaveBeenCalledOnce();
});

it("discards records that arrive after a change of examiner session", async () => {
  const { handleSearch, switchSession } = handlers();
  mockInvoke.mockResolvedValueOnce(undefined).mockImplementationOnce(async () => {
    switchSession("B");
    return [{source:"notes", id:"other", snippet:"old", rank:0}];
  });
  expect(await handleSearch("term", {source:"records"})).toEqual([]);
  expect(mockInvoke).toHaveBeenCalledTimes(2);
});
