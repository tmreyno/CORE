import { ask } from "@tauri-apps/plugin-dialog";
import { createRoot } from "solid-js";
import { expect, it, vi } from "vitest";
import { mockInvoke, mockListen } from "../../__tests__/setup";
import type { FileManager } from "@/features/evidence/hooks/useFileManager";
import { useHashManager } from "../useHashManager";

vi.mock("@/features/settings/components/preferences", () => ({ getPreference: () => 0 }));
vi.mock("../../utils/platform", async (original) => ({
  ...(await original<typeof import("../../utils/platform")>()),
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
