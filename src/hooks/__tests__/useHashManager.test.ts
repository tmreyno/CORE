import { createRoot } from "solid-js";
import { expect, it, vi } from "vitest";
import { mockInvoke, mockListen } from "../../__tests__/setup";
import type { FileManager } from "../useFileManager";
import { useHashManager } from "../useHashManager";

vi.mock("../../components/preferences", () => ({ getPreference: () => 0 }));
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
