import { ask } from "@tauri-apps/plugin-dialog";
import { createRoot, createSignal } from "solid-js";
import { expect, it, vi } from "vitest";
import { mockInvoke, mockListen } from "@/__tests__/setup";
import type { ContainerInfo } from "@/types";
import type { FileManager } from "@/features/evidence/hooks/useFileManager";
import { useHashManager } from "../useHashManager";
import { useHashHistory } from "../useHashHistory";

vi.mock("@/features/settings/components/preferences", () => ({ getPreference: () => 0 }));
vi.mock("@/utils/platform", async (original) => ({
  ...(await original<typeof import("@/utils/platform")>()),
  isTauri: true,
}));

it("retains verification errors for reports across metadata updates and clears them on close", async () => {
  await createRoot(async (dispose) => {
    const path = "/case/image.E01";
    const error = "Missing segment 3";
    const manager = {
      fileInfoMap: () => new Map(),
      discoveredFiles: () => [{ path, filename: "image.E01", container_type: "E01", size: 1024 }],
      selectedFiles: () => new Set([path]),
      setWorking: vi.fn(),
      setError: vi.fn(),
      updateFileStatus: vi.fn(),
    } as unknown as FileManager;
    mockListen.mockResolvedValue(vi.fn());
    mockInvoke.mockImplementation(async (cmd: string) =>
      cmd === "batch_hash" ? [{ path, error, algorithm: "MD5" }] : undefined,
    );
    try {
      const hashes = useHashManager(manager);
      vi.mocked(ask).mockResolvedValueOnce(true);
      await hashes.hashSelectedFiles();
      manager.updateFileStatus(path, "loaded", 100);
      expect(hashes.verificationErrors().get(path)).toEqual({ status: "error", error });
      expect(hashes.fileHashMap().has(path)).toBe(false);
      expect(manager.setError).toHaveBeenCalledWith(expect.stringContaining("1 could not be hashed"));
      const original = manager.discoveredFiles();
      hashes.invalidateChangedImages(original, original);
      expect(hashes.verificationErrors().has(path)).toBe(true);
      hashes.setFileHashMap(new Map([[path, { algorithm: "MD5", hash: "old" }]]));
      hashes.invalidateChangedImages(original, [{ ...original[0], segment_count: 3 }]);
      expect(hashes.verificationErrors().has(path)).toBe(false);
      expect(hashes.fileHashMap().has(path)).toBe(false);
      hashes.setFileHashMap(new Map([[path, { algorithm: "MD5", hash: "old" }]]));
      hashes.invalidateChangedImages(original, [{ ...original[0], segment_revision: "changed" }]);
      expect(hashes.fileHashMap().has(path)).toBe(false);
      hashes.clearAll();
      expect(hashes.verificationErrors().size).toBe(0);
    } finally {
      dispose();
    }
  });
});

it("asks before verifying one or all three and never changes the investigator selection", async () => {
  await createRoot(async dispose => {
    const files = ["a","b","c"].map(name => ({path:"/"+name,filename:name,size:42}));
    const selected = new Set(["/b"]);
    const manager = { fileInfoMap: () => new Map(), discoveredFiles: () => files, selectedFiles: () => selected,
      setSelectedFiles:vi.fn(), updateFileStatus:vi.fn(), setError:vi.fn() } as unknown as FileManager;
    const askScope = vi.mocked(ask).mockResolvedValue(false);
    try {
      const hashes = useHashManager(manager);
      await hashes.hashSelectedFiles();
      expect(askScope.mock.calls[askScope.mock.calls.length - 1]?.[0]).toContain("1 of 3");
      expect(askScope.mock.calls[askScope.mock.calls.length - 1]?.[0]).toContain("/b");
      await hashes.hashAllFiles();
      expect(askScope.mock.calls[askScope.mock.calls.length - 1]?.[0]).toContain("3 of 3");
      await hashes.hashSelectedFiles();
      expect(askScope.mock.calls[askScope.mock.calls.length - 1]?.[0]).toContain("1 of 3");
      await hashes.retryVerification("/a");
      expect(askScope.mock.calls[askScope.mock.calls.length - 1]?.[0]).toContain("1 of 3");
      expect(askScope.mock.calls[askScope.mock.calls.length - 1]?.[0]).toContain("/a");
      expect(askScope.mock.calls[askScope.mock.calls.length - 1]?.[0]).not.toContain("/b");
      expect(manager.updateFileStatus).not.toHaveBeenCalled();
      expect(manager.setSelectedFiles).not.toHaveBeenCalled();
      expect([...selected]).toEqual(["/b"]);
    } finally { dispose(); }
  });
});

it("stops waiting files without marking them corrupt or verified", async () => {
  await createRoot(async dispose => {
    const files = ["a","b"].map(name => ({path:"/"+name,filename:name,container_type:"E01",size:42}));
    const manager = {
      discoveredFiles: () => files, fileInfoMap: () => new Map(), selectedFiles: () => new Set<string>(),
      setWorking:vi.fn(), setError:vi.fn(), setOk:vi.fn(), updateFileStatus:vi.fn(), updateFileStatusThrottled:vi.fn(),
    } as unknown as FileManager;
    const hashes = useHashManager(manager);
    let drive!: (args: {payload:{drives:[]}}) => void;
    mockListen.mockImplementation(async (event?:string, fn?:typeof drive) => {
      if (event === "batch-drive-info" && fn) drive=fn;
      return () => {};
    });
    let finish!: () => void;
    mockInvoke.mockImplementation(async cmd => {
      if (cmd !== "batch_hash") return;
      drive({payload:{drives:[]}});
      await new Promise<void>(resolve => {finish=resolve;});
      return files.map(file => ({path:file.path,error:"Cancelled before verification started"}));
    });
    try {
      vi.mocked(ask).mockResolvedValueOnce(true);
      const pending = hashes.hashAllFiles();
      await vi.waitFor(() => expect(hashes.activeBatches()[0]?.ready).toBe(true));
      await hashes.pauseHashQueue();
      expect(hashes.activeBatches()[0].paused).toBe(true);
      await hashes.resumeHashQueue();
      expect(hashes.activeBatches()[0].paused).toBe(false);
      await hashes.stopHashQueue();
      expect(hashes.activeBatches()[0].stopping).toBe(true);
      finish();
      await pending;
      expect(hashes.verificationErrors().size).toBe(0);
      expect(hashes.fileHashMap().size).toBe(0);
      expect(manager.setOk).toHaveBeenCalledWith(expect.stringContaining("2 cancelled"));
    } finally {dispose();}
  });
});

it("ignores delayed verification errors after a case is closed", async () => {
  await createRoot(async dispose => {
    const path = "/case/closed.E01";
    const manager = {
      discoveredFiles: () => [{path, filename:"closed.E01", container_type:"E01", size:50}],
      fileInfoMap: () => new Map(), selectedFiles: () => new Set([path]),
      setWorking: vi.fn(), setError: vi.fn(), setOk: vi.fn(), updateFileStatus: vi.fn(),
    } as unknown as FileManager;
    const hashes = useHashManager(manager);
    let finish: (() => void) | undefined;
    mockInvoke.mockImplementation(async cmd => {
      if (cmd !== "batch_hash") return;
      await new Promise<void>(resolve => {finish=resolve;});
      return [{path, error:"Old case error"}];
    });
    try {
      vi.mocked(ask).mockResolvedValueOnce(true);
      const pending = hashes.hashSelectedFiles();
      await vi.waitFor(() => expect(finish).toBeDefined());
      hashes.clearAll();
      finish!();
      await pending;
      expect(hashes.activeBatches()).toEqual([]);
      expect(hashes.verificationErrors().size).toBe(0);
      expect(manager.setError).not.toHaveBeenCalled();
      expect(manager.setOk).not.toHaveBeenCalled();
    } finally {dispose();}
  });
});

it("restores digest origins and prior comparisons without verifying evidence on load", () => {
  createRoot(dispose => {
    const manager = useHashHistory({ fileInfoMap: () => new Map() });
    const image = "/case/disk.E01";
    const digest = "d".repeat(64);
    const base = { algorithm: "SHA-256", hash_value: digest, computed_at: "2026-03-01T00:00:00.9999999Z" };
    const record = { result: "match" as const, verified_against: digest, verified_at: "2026-03-01T00:01:00.7777777Z" };
    try {
      manager.restoreHashHistory({ [image]: [
        { ...base, source: "stored" },
        { ...base, source: "verified", comparison_source: "stored", verification: record },
        { ...base, source: "computed", comparison_source: "history", verification: record },
        { ...base, source: "verified", verification: { ...record, verified_against: "e".repeat(64) } },
        { ...base, source: "invalid", verification: record },
        { ...base, verification: { ...record, result: "pending" } },
        { ...base, verification: record },
        { ...base, computed_at: "" },
      ] });
      const rows = manager.hashHistory().get(image)!;
      expect(rows.map(r => r.source)).toEqual(["stored","verified","computed","unknown","unknown","unknown","unknown","unknown"]);
      expect(rows.every(r => r.verified === undefined)).toBe(true);
      expect(rows.map(r => r.recorded?.verification)).toEqual([
        undefined, record, undefined, undefined, undefined, undefined, record, undefined,
      ]);
      expect(rows[1].recorded?.computed_at).toBe(base.computed_at);
      expect(rows[2].comparison_source).toBe("history");
      expect(rows[6].comparison_source).toBeUndefined();
      expect(rows[7].timestamp.getTime()).toBe(0);
      expect(manager.fileHashMap().size).toBe(0);
    } finally { dispose(); }
  });
});

it("imports companion log outcomes only as references and reloads the same path in each case", () => {
  const [fileInfoMap, setFileInfoMap] = createSignal(new Map<string, ContainerInfo>());
  const { history, dispose } = createRoot(dispose => ({ history: useHashHistory({ fileInfoMap }), dispose }));
  const path = "/case/disk.E01";
  const refs = [
    { algorithm: "MD5", hash: "a".repeat(32), verified: true },
    { algorithm: "SHA1", hash: "b".repeat(40), verified: false },
  ];
  const checkReferences = () => {
    const entries = history.hashHistory().get(path);
    expect(entries?.map(h => h.hash)).toEqual(refs.map(r => r.hash));
    for (const entry of entries!) {
      expect(entry.source).toBe("stored");
      expect(entry.verified).toBeUndefined();
      expect(entry.verified_against).toBeUndefined();
    }
    expect(history.fileHashMap().size).toBe(0);
  };
  try {
    for (let i = 0; i < 2; i++) {
      history.importPreloadedStoredHashes(new Map([[path, refs]]));
      checkReferences();
      history.clearAll();
      expect(history.hashHistory().size).toBe(0);
    }
    setFileInfoMap(new Map([[path, {
      container: "E01",
      companion_log: { log_path: path + ".txt", stored_hashes: refs, segment_list: [], segment_hashes: [] },
    }]]));
    checkReferences();
  } finally { dispose(); }
});

it("preserves raw stored times and distinguishes a genuine epoch from a legacy fallback", () => {
  createRoot(dispose => {
    const manager = useHashHistory({ fileInfoMap: () => new Map() });
    const image = "/case/disk.E01";
    const epoch = "1970-01-01T00:00:00.000Z";
    const raw = "2026-12-25 6:8:3";
    const precise = "2026-12-25T06:08:03.1234567-09:00";
    const timestamps = [undefined, epoch, raw, precise];
    const refs = timestamps.map((timestamp,i) => ({ hash: String(i).repeat(32), algorithm: "MD5", timestamp }));
    try {
      manager.importPreloadedStoredHashes(new Map([[image, refs]]));
      const entries = manager.hashHistory().get(image)!;
      expect(entries.map(h => h.recorded?.computed_at)).toEqual(["",epoch,raw,precise]);
      expect(entries.map(h => h.recorded?.timestamp_recorded)).toEqual([false,true,true,true]);
      const base = { source:"stored", algorithm:"MD5", hash_value:refs[0].hash, computed_at:epoch };
      manager.restoreHashHistory({ [image]: [base, { ...base, timestamp_recorded:true }] });
      expect(manager.hashHistory().get(image)!.map(h=>h.recorded?.timestamp_recorded)).toEqual([false,true]);
    } finally { dispose(); }
  });
});

it("merges later references without hiding a computation or importing companion status", () => {
  const [fileInfoMap, setFileInfoMap] = createSignal(new Map<string, ContainerInfo>());
  const { manager, dispose } = createRoot(dispose => ({ manager: useHashHistory({ fileInfoMap }), dispose }));
  const path = "/case/new.E01";
  const md5 = "a".repeat(32);
  const short = { algorithm: "XXH64", hash: "b".repeat(16) };
  try {
    manager.restoreHashHistory({ [path]: [{
      source: "computed", algorithm: "MD5", hash_value: md5, computed_at: "2026-10-04T12:30:00Z",
    }] });
    setFileInfoMap(new Map([[path, { container: "E01" }]]));
    manager.importPreloadedStoredHashes(new Map([[path, [short]]]));
    const references = [
      { algorithm: "MD5", hash: md5, verified: true },
      { algorithm: "XXHASH64", hash: short.hash.toUpperCase() },
      { algorithm: "MD5", hash: "z".repeat(32) },
    ];
    setFileInfoMap(new Map([[path, {
      container: "E01",
      companion_log: { log_path: path + ".txt", stored_hashes: references, segment_list: [], segment_hashes: [] },
    }]]));
    const entries = manager.hashHistory().get(path)!;
    expect(entries.map(row => [row.hash, row.source])).toEqual([
      [md5, "stored"], [short.hash, "stored"], [md5, "computed"],
    ]);
    expect(entries.every(row => row.verified === undefined)).toBe(true);
  } finally { dispose(); }
});

it("preserves an impossible source date but rejects it as a verification instant", () => {
  const { manager, dispose } = createRoot(dispose => ({
    manager: useHashHistory({ fileInfoMap: () => new Map() }), dispose,
  }));
  const badTime = "2026-02-29T04:05:06Z";
  const hash = "b".repeat(40);
  try {
    manager.restoreHashHistory({ image: [{
      source: "verified", algorithm: "SHA1", hash_value: hash, computed_at: badTime,
      verification: { result: "match", verified_at: badTime, verified_against: hash },
    }] });
    const [row] = manager.hashHistory().get("image")!;
    expect(row.source).toBe("unknown");
    expect(row.recorded?.verification).toBeUndefined();
    expect(row.recorded?.computed_at).toBe(badTime);
  } finally { dispose(); }
});
