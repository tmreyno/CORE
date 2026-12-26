// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/** Reference lookup, verification and persistence shared by single and batch hashing. */
import * as commonNative from "@/api/native";
import * as native from "@/features/hashing/api/native";
import type { ContainerInfo, DiscoveredFile } from "@/types";
import { normalizeError } from "@/utils";
import { logAuditAction } from "@/utils/telemetry";
import { getBasename } from "@/utils/pathUtils";
import { collectStoredHashes, determineVerification } from "./hashUtils";
import { logger } from "@/utils/logger";
import { generateId } from "@/types/project";
import { buildLocalFileHashSourceFields } from "@/utils/hashSourceIdentity";
import { isTauri } from "@/utils/platform";
import type { UseHashComputationDeps } from "./useHashComputation";

const log = logger.scope("HashComputation");

export function createHashResults(deps: UseHashComputationDeps, getGeneration: () => number) {
  const {
    fileInfoMap, fileHashMap, setFileHashMap, onComputedHashesChanged,
    hashHistory, recordHashToHistory, updateFileStatus,
  } = deps;

  // Single-file hashing awaits persistence. The batch handler schedules it
  // in the background. Never attach a late verification to the next case.
  const persistHashToDb = async (
    filePath: string,
    algorithm: string,
    hash: string,
    computedAt: string,
    verified: boolean | null,
    verifiedAgainst: string | undefined,
    comparisonSource: "stored" | "history" | undefined,
  ): Promise<void> => {
    if (!isTauri) {
      return;
    }

    const owner = getGeneration();
    const hashRecordId = generateId();
    try {
      await native.projectDbInsertHash({
        hash: {
          id: hashRecordId,
          fileId: filePath,
          ...buildLocalFileHashSourceFields(filePath),
          algorithm,
          hashValue: hash,
          computedAt,
          source: "computed",
        },
      });

      if (owner !== getGeneration()) return;
      if (comparisonSource === "stored" && verified !== null && verifiedAgainst) {
        await native.projectDbInsertVerification({
          v: {
            id: generateId(),
            hashId: hashRecordId,
            verifiedAt: computedAt,
            result: verified ? "match" : "mismatch",
            expectedHash: verifiedAgainst,
            actualHash: hash,
          },
        });
      }
    } catch (dbErr) {
      log.warn(`Failed to persist hash record to .ffxdb: ${normalizeError(dbErr)}`);
    }
  };

  const readReferenceInfo = async (file: DiscoveredFile, requireFresh = false) => {
    const cached = fileInfoMap().get(file.path);
    if (!isTauri || !/\.(?:[el]x?01|ad1)$/i.test(file.filename)) return cached;
    // Restored segments and replacement logs can invalidate cached references.
    // Guarded image checks must always compare against freshly read metadata.
    const isAd1 = /\.ad1$/i.test(file.filename);
    if (!requireFresh && !isAd1 && collectStoredHashes(file.path, cached).length) return cached;
    try {
      const info = await commonNative.logicalInfoFast<ContainerInfo>({ inputPath: file.path });
      if (requireFresh && !info) throw new Error("Reference metadata unavailable.");
      return info;
    } catch (error) {
      log.warn("Could not read reference hashes", error);
      if (requireFresh || isAd1) throw error;
      return cached;
    }
  };

  const handleHashCompleted = (
    filePath: string,
    hash: string,
    algorithm: string,
    file: DiscoveredFile | undefined,
    referenceInfo?: ContainerInfo,
  ): {
    computedAt: string;
    verified: boolean | null;
    verifiedAgainst: string | undefined;
    comparisonSource: "stored" | "history" | undefined;
  } => {
    const info = referenceInfo ?? fileInfoMap().get(filePath);
    const storedHashes = collectStoredHashes(filePath, info);
    const history = hashHistory().get(filePath) ?? [];
    const computedAt = new Date().toISOString();
    const { verified, verifiedAgainst, comparisonSource } = determineVerification(hash, algorithm, storedHashes, history);

    // Update hash map
    const hashMap = new Map(fileHashMap());
    hashMap.set(filePath, {
      algorithm,
      hash,
      verified,
      computedAt,
      verifiedAgainst,
      comparisonSource,
    });
    setFileHashMap(hashMap);
    onComputedHashesChanged?.();

    if (verified === false) {
      updateFileStatus(filePath, "error", 100, "Hash mismatch");
    } else {
      updateFileStatus(filePath, "hashed", 100);
    }

    if (file) {
      recordHashToHistory(file, algorithm, hash, {
        computedAt,
        verified,
        verifiedAgainst,
        comparisonSource,
      });
    }

    logAuditAction("hash_computed", {
      file: filePath,
      filename: file?.filename ?? getBasename(filePath) ?? filePath,
      algorithm,
      hash,
      verified,
      verifiedAgainst,
      comparisonSource,
    });

    return {
      computedAt,
      verified,
      verifiedAgainst,
      comparisonSource,
    };
  };

  // A previous successful run remains in history, but cannot represent a new attempt.
  const clearCurrentHashes = (paths: Iterable<string>) => {
    const next = new Map(fileHashMap());
    for (const path of paths) next.delete(path);
    if (next.size !== fileHashMap().size) {
      setFileHashMap(next);
      onComputedHashesChanged?.();
    }
  };

  return { persistHashToDb, readReferenceInfo, handleHashCompleted, clearCurrentHashes };
}
