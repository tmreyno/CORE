import { ask } from "@tauri-apps/plugin-dialog";
import { createRoot, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { mockInvoke, mockListen } from "../../__tests__/setup";
import type { DiscoveredFile } from "../../types";
import type { FileHashInfo } from "../../types/hash";
import { useHashComputation } from "../useHashComputation";
import { useHashHistory } from "../useHashHistory";
import { determineVerification } from "../hashUtils";

vi.mock("../../utils/platform", () => ({ isTauri: true }));
vi.mock("@/features/settings/components/preferences", () => ({ getPreference: () => false }));
vi.mock("../../utils/telemetry", () => ({ logAuditAction: vi.fn() }));
vi.mock("../project/useProjectDbSync", () => ({ dbSync: { upsertEvidenceFile: vi.fn() } }));

const path = "/evidence/case.E01";
const file: DiscoveredFile = { path, filename: "case.E01", size: 8192, container_type: "E01" };
const hash = "1".repeat(32);
const algorithm = "MD5";

describe("EWF verification status", () => {
  it.each(["disk.E01", "archive.L01", "copy.Ex01", "evidence.ad1"])("treats both stored outcomes as historical on reopening %s", filename => {
    createRoot((dispose) => {
      const manager = useHashHistory({ fileInfoMap: () => new Map() });
      for (const verified of [true, false]) {
        manager.restoreFileHashMap({ [filename]: { hash, algorithm, verified, verified_against: hash, comparison_source: "stored" } });
        expect(manager.fileHashMap().get(filename)).toMatchObject({
          hash, verified: null, fromProjectCache: true, verifiedAgainst: undefined, comparisonSource: undefined,
        });
      }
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
        vi.mocked(ask).mockResolvedValueOnce(true);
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

it.each(["active", "detached"])("links a verification to its own project only (%s)", async mode => {
  await createRoot(async dispose => {
    const [fileHashMap, setFileHashMap] = createSignal(new Map<string, FileHashInfo>());
    const [selectedFiles, setSelectedFiles] = createSignal(new Set([path]));
    const computation = useHashComputation({
      discoveredFiles: () => [file], selectedFiles, setSelectedFiles, fileHashMap, setFileHashMap,
      fileInfoMap: () => new Map(), hashHistory: () => new Map(),
      selectedHashAlgorithm: () => algorithm, recordHashToHistory: vi.fn(),
      updateFileStatus: vi.fn(), updateFileStatusThrottled: vi.fn(), loadFileInfo: vi.fn(),
      setWorking: vi.fn(), setOk: vi.fn(), setError: vi.fn(),
    });
    mockInvoke.mockImplementation(async (command) => {
      if (command === "e01_v3_verify") return hash;
      if (command === "logical_info_fast") return { e01: { stored_hashes: [{ hash, algorithm }] } };
      if (command === "project_db_insert_hash" && mode === "detached") computation.detachProject();
    });
    try {
      await expect(computation.hashSingleFile(file)).resolves.toBe(hash);
      const insert = mockInvoke.mock.calls.find(([cmd]) => cmd === "project_db_insert_hash");
      expect(insert?.[1].hash.id).toBeTruthy();
      const records = mockInvoke.mock.calls.filter(([cmd]) => cmd === "project_db_insert_verification");
      if (mode === "active") {
        expect(records).toHaveLength(1);
        expect(records[0][1].v).toMatchObject({ hashId: insert?.[1].hash.id, result: "match" });
      } else {
        expect(records).toEqual([]);
      }
    } finally {
      dispose();
    }
  });
});
