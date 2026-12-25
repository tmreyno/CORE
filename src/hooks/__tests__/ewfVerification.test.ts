import { createRoot, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { mockInvoke, mockListen } from "../../__tests__/setup";
import type { DiscoveredFile } from "../../types";
import type { FileHashInfo } from "../../types/hash";
import { useHashComputation } from "../useHashComputation";
import { useHashHistory } from "../useHashHistory";
import { determineVerification } from "../hashUtils";

vi.mock("../../utils/platform", () => ({ isTauri: true }));
vi.mock("../../components/preferences", () => ({ getPreference: () => false }));
vi.mock("../../utils/telemetry", () => ({ logAuditAction: vi.fn() }));
vi.mock("../project/useProjectDbSync", () => ({ dbSync: { upsertEvidenceFile: vi.fn() } }));

const path = "/evidence/case.E01";
const file: DiscoveredFile = { path, filename: "case.E01", size: 8192, container_type: "E01" };
const hash = "1".repeat(32);
const algorithm = "MD5";

describe("EWF verification status", () => {
  it("requires fresh verification after opening a saved EWF project", () => {
    createRoot((dispose) => {
      const manager = useHashHistory({ fileInfoMap: () => new Map() });
      manager.restoreFileHashMap({ [path]: { hash, algorithm, verified: true } });
      expect(manager.fileHashMap().get(path)).toMatchObject({ hash, verified: null });
      dispose();
    });
  });

  it("rejects conflicting stored references even when the first matches", () => {
    expect(determineVerification(hash, algorithm, [
      { algorithm, hash, source: "container" },
      { algorithm, hash: "2".repeat(32), source: "companion" },
    ], [])).toMatchObject({ verified: false, verifiedAgainst: "2".repeat(32) });
  });

  it.each(["single", "batch", "missing event", "success"])("uses only current results for %s", async (mode) => {
    await createRoot(async (dispose) => {
      const [fileHashMap, setFileHashMap] = createSignal(new Map<string, FileHashInfo>([
        [path, { hash, algorithm, verified: true, computedAt: new Date().toISOString() }],
      ]));
      const [selectedFiles, setSelectedFiles] = createSignal(new Set([path]));
      let send: (e: { payload: Record<string, unknown> }) => void;
      mockListen.mockImplementation(async (event?: string, callback?: typeof send) => {
        if (event === "batch-progress" && callback) send = callback;
        return () => {};
      });
      const setOk = vi.fn();
      const setError = vi.fn();
      const recordHashToHistory = vi.fn();
      const computation = useHashComputation({
        discoveredFiles: () => [file], selectedFiles, setSelectedFiles, fileHashMap, setFileHashMap,
        fileInfoMap: () => new Map(), hashHistory: () => new Map(),
        selectedHashAlgorithm: () => algorithm, recordHashToHistory,
        updateFileStatus: vi.fn(), updateFileStatusThrottled: vi.fn(), loadFileInfo: vi.fn(),
        setWorking: vi.fn(), setOk, setError,
      });
      mockInvoke.mockImplementation(async (command) => {
        if (command === "e01_v3_verify") throw new Error("checksum error");
        if (command !== "batch_hash") return;
        const result = mode === "success" ? { path, hash, algorithm } : { path, error: "checksum error" };
        if (mode !== "missing event") {
          send({ payload: { ...result, status: mode === "success" ? "completed" : "error" } });
          send({ payload: { path, status: "progress", percent: 98 } });
        }
        return [result];
      });
      if (mode === "single") {
        await expect(computation.hashSingleFile(file)).rejects.toThrow("checksum error");
      } else {
        await computation.hashSelectedFiles();
      }
      if (mode === "success") {
        expect(fileHashMap().get(path)?.verified).toBeNull();
        expect(setOk).toHaveBeenCalledWith("Hashed 1/1 files");
      } else {
        expect(fileHashMap().has(path)).toBe(false);
        expect(setOk).not.toHaveBeenCalled();
        expect(recordHashToHistory).not.toHaveBeenCalled();
        if (mode !== "single") {
          expect(setError).toHaveBeenCalledWith(expect.stringContaining("1 could not be hashed"));
          expect(setError).not.toHaveBeenCalledWith(expect.stringContaining("1 mismatched"));
        }
      }
      dispose();
    });
  });
});
