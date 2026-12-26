// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * @fileoverview Hash computation operations
 *
 * Contains the IPC-heavy functions that actually compute hashes:
 *   - hashSingleFile  — hash one evidence file
 *   - hashSelectedFiles — batch-hash all selected files (parallel, with progress)
 *   - hashAllFiles — verify all without changing selection
 *
 * Extracted from useHashManager.ts to isolate computation logic
 * from state management (useHashHistory.ts).
 */

import * as native from "@/features/hashing/api/native";
import { listen } from "@tauri-apps/api/event";
import { ask } from "@tauri-apps/plugin-dialog";
import type { Accessor, Setter } from "solid-js";
import type { ContainerInfo, DiscoveredFile } from "@/types";
import type { HashSourceResult, ProjectDbEvidenceFile, ProjectDbHashSourceResult } from "@/api/commands";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree/types";
import { normalizeError, formatBytes } from "@/utils";
import { logAuditAction } from "@/utils/telemetry";
import { getBasename } from "@/utils/pathUtils";
import { getPreference } from "@/features/settings/components/preferences";
import { hashContainer } from "./hashUtils";
import { createHashBatch } from "./hashBatch";
import { createHashResults } from "./hashResults";
import type { HashAlgorithmName, HashHistoryEntry, FileHashInfo } from "@/types/hash";
import { logger } from "@/utils/logger";
import { buildEvidenceSourceInput } from "@/features/evidence/model/evidenceSourceInput";
import { isTauri } from "@/utils/platform";

const log = logger.scope("HashComputation");

function evidenceFileRecordForHashTarget(
  file: DiscoveredFile | null | undefined,
  entry?: SelectedEntry,
): ProjectDbEvidenceFile | undefined {
  if (file) {
    return {
      id: file.path,
      path: file.path,
      filename: file.filename,
      containerType: file.container_type,
      totalSize: file.size,
      segmentCount: file.segment_count ?? 1,
      discoveredAt: new Date().toISOString(),
      created: file.created ?? null,
      modified: file.modified ?? null,
    };
  }

  if (!entry) return undefined;

  const containerPath = entry.isDiskFile ? entry.entryPath : entry.containerPath;
  return {
    id: containerPath,
    path: containerPath,
    filename: getBasename(containerPath) ?? containerPath,
    containerType: entry.containerType ?? "container",
    totalSize: entry.isDiskFile ? entry.size : 0,
    segmentCount: 1,
    discoveredAt: new Date().toISOString(),
    created: null,
    modified: null,
  };
}

// ─── Types ──────────────────────────────────────────────────────────────────

export interface UseHashComputationDeps {
  // From FileManager
  discoveredFiles: Accessor<DiscoveredFile[]>;
  selectedFiles: Accessor<Set<string>>;
  setSelectedFiles: Setter<Set<string>>;
  fileInfoMap: Accessor<Map<string, ContainerInfo>>;
  setWorking: (msg: string) => void;
  setOk: (msg: string) => void;
  setError: (msg: string) => void;
  updateFileStatus: (path: string, status: string, progress: number, error?: string, chunksProcessed?: number, chunksTotal?: number) => void;
  /** Throttled variant for high-frequency progress events (batched per animation frame). */
  updateFileStatusThrottled: (path: string, status: string, progress: number, error?: string, chunksProcessed?: number, chunksTotal?: number) => void;
  loadFileInfo: (file: DiscoveredFile, includeTree?: boolean) => Promise<ContainerInfo>;

  // From HashHistory
  selectedHashAlgorithm: Accessor<HashAlgorithmName>;
  fileHashMap: Accessor<Map<string, FileHashInfo>>;
  setFileHashMap: Setter<Map<string, FileHashInfo>>;
  onComputedHashesChanged?: () => void;
  hashHistory: Accessor<Map<string, HashHistoryEntry[]>>;
  recordHashToHistory: (
    file: DiscoveredFile,
    algorithm: string,
    hash: string,
    options?: {
      computedAt?: string;
      verified?: boolean | null;
      verifiedAgainst?: string;
      comparisonSource?: "stored" | "history";
    },
  ) => void;
}

// ─── Batch Progress Types ───────────────────────────────────────────────────

export interface HashBatchProgress {
  ready?: boolean;
  stopping?: boolean;
  controlError?: string;
  algorithm: string;
  /** Unique batch ID */
  id: string;
  /** Total files in this batch */
  totalFiles: number;
  /** Number of files completed so far */
  completedFiles: number;
  /** Overall percent (0-100) */
  percent: number;
  /** Whether this batch is paused */
  paused: boolean;
  /** Whether this batch has finished */
  done: boolean;
}

interface HashSourceProgressEvent {
  sourceId: string;
  current: number;
  total: number;
  percent: number;
}

// ─── Hook ───────────────────────────────────────────────────────────────────

export function useHashComputation(deps: UseHashComputationDeps) {
  const {
    setWorking,
    setOk,
    setError,
    updateFileStatus,
    selectedHashAlgorithm,
    fileHashMap,
    setFileHashMap,
    onComputedHashesChanged,
  } = deps;

  // In-flight reads may finish after closing a case. All operations share
  // this counter so their callbacks can reject stale results.
  let generation = 0;
  const getGeneration = () => generation;
  const results = createHashResults(deps, getGeneration);
  const { persistHashToDb, readReferenceInfo, handleHashCompleted, clearCurrentHashes } = results;
  const { detachBatch, ...batch } = createHashBatch(deps, getGeneration, results);

  const detachProject = () => {
    generation++;
    detachBatch();
  };

  // ── hashSingleFile ────────────────────────────────────────────────────

  const hashSingleFile = async (
    file: DiscoveredFile,
    requestedAlgorithm?: HashAlgorithmName,
    beforePublish?: () => Promise<void>,
  ): Promise<string | undefined> => {
    const current = generation;
    log.debug(`hashSingleFile called for ${file.filename}, path=${file.path}, size=${file.size}`);
    console.warn(`[HASH-DIAG] hashSingleFile: file=${file.filename}, container_type=${file.container_type}, path=${file.path}, size=${file.size}`);

    // Check if confirmation is required
    if (getPreference("confirmBeforeHash")) {
      if (!isTauri) {
        log.info("Skipping native hash confirmation outside Tauri runtime");
      } else {
        log.debug("Showing confirmation dialog");
        const confirmed = await ask(
          `Compute hash for "${file.filename}" (${formatBytes(file.size)})?\n\nThis may take some time for large files.`,
          { title: "Confirm Hash", kind: "info" },
        );
        if (!confirmed) {
          log.debug("User cancelled hash operation");
          return;
        }
      }
    }

    const algorithm = requestedAlgorithm ?? selectedHashAlgorithm();
    log.debug(`Starting hash with algorithm=${algorithm}`);
    if (current !== generation) return;
    clearCurrentHashes([file.path]);
    updateFileStatus(file.path, "hashing", 0);

    // Listen for progress events
    const unlisten = isTauri
      ? await listen<{ path: string; percent: number }>("verify-progress", (e) => {
          if (current === generation && e.payload.path === file.path) {
            console.warn(`[HASH-DIAG] verify-progress: path=${e.payload.path}, percent=${e.payload.percent}`);
            updateFileStatus(file.path, "hashing", e.payload.percent);
          }
        })
      : () => {};

    try {
      if (current !== generation) return;
      // Get file extension for hash routing
      const extension = file.filename.split(".").pop()?.toLowerCase() || "";

      // Compute hash using unified hash utility
      console.warn(`[HASH-DIAG] calling hashContainer: path=${file.path}, ext=${extension}, algo=${algorithm}`);
      const hash = await hashContainer(file.path, extension, algorithm);
      console.warn(`[HASH-DIAG] hashContainer returned: hash=${hash?.substring(0, 16)}...`);

      if (current !== generation) return;
      const reference = await readReferenceInfo(file, !!beforePublish);
      if (current !== generation) return;
      if (beforePublish) {
        // Recheck the segment set before any result reaches history, reports or the DB.
        await beforePublish();
        if (current !== generation) return;
      }
      // Verify, persist, and record using shared handler
      const { computedAt, verified, verifiedAgainst, comparisonSource } = handleHashCompleted(
        file.path,
        hash,
        algorithm.toUpperCase(),
        file,
        reference,
      );
      console.warn(`[HASH-DIAG] handleHashCompleted done: verified=${verified}, verifiedAgainst=${verifiedAgainst}, comparisonSource=${comparisonSource}`);

      log.debug(`Hash complete: ${algorithm}=${hash.substring(0, 16)}... verified=${verified}`);
      const report = verified === false ? setError : setOk;
      report(
        `Hash computed: ${algorithm.toUpperCase()} ${hash.substring(0, 16)}…${
          verified === true
            ? " ✓ Verified"
            : verified === false
              ? " ✗ MISMATCH"
              : comparisonSource === "history"
                ? " Repeat match"
                : ""
        }`,
      );

      // Write-through: await DB persistence for single-file (forensic integrity)
      await persistHashToDb(
        file.path,
        algorithm.toUpperCase(),
        hash,
        computedAt,
        verified,
        verifiedAgainst,
        comparisonSource,
      );

      // Copy to clipboard if preference enabled
      if (getPreference("copyHashToClipboard")) {
        try {
          await navigator.clipboard.writeText(hash);
        } catch {
          // Ignore clipboard failures
        }
      }

      return hash;
    } catch (err) {
      if (current !== generation) return;
      const errMsg = normalizeError(err);
      console.warn(`[HASH-DIAG] hashSingleFile ERROR: ${errMsg}`);
      log.warn(`Hash computation failed: ${errMsg}`);
      updateFileStatus(file.path, "error", 0, errMsg);
      throw err;
    } finally {
      unlisten();
    }
  };

  // ── hashEntry ─────────────────────────────────────────────────────────

  const hashEntry = async (
    entry: SelectedEntry,
    parentFile?: DiscoveredFile | null,
  ): Promise<string | undefined> => {
    const current = generation;
    if (entry.isDir) {
      setError("Cannot hash a directory entry");
      return;
    }

    const source = buildEvidenceSourceInput(parentFile ?? null, entry);
    if (!source) {
      setError("No hashable source selected");
      return;
    }

    if (!isTauri && import.meta.env.MODE !== "test") {
      setError("Source entry hashing is available in the desktop app.");
      return;
    }

    if (getPreference("confirmBeforeHash")) {
      if (!isTauri) {
        log.info("Skipping native source-entry hash confirmation outside Tauri runtime");
      } else {
        const confirmed = await ask(
          `Compute hash for "${entry.name}" (${formatBytes(entry.size)})?\n\nThis hashes the selected source entry, not just the parent container file.`,
          { title: "Confirm Hash", kind: "info" },
        );
        if (!confirmed) return;
      }
    }

    const algorithm = selectedHashAlgorithm();
    if (current !== generation) return;
    const initialStatusKey = `${entry.containerPath}:${entry.entryPath}`;
    updateFileStatus(initialStatusKey, "hashing", 0);
    setWorking(`# Hashing ${entry.name || entry.entryPath}...`);

    const unlisten = await listen<HashSourceProgressEvent>("hash-source-progress", (event) => {
      if (current !== generation) return;
      updateFileStatus(event.payload.sourceId, "hashing", event.payload.percent);
    });

    try {
      const evidenceFile = evidenceFileRecordForHashTarget(parentFile, entry);
      const projectDbOpen = await native.projectDbIsOpen().catch(() => false);
      if (current !== generation) return;
      let hashResult: HashSourceResult;

      if (projectDbOpen) {
        const persisted = await native.projectDbHashSourceAndInsert<ProjectDbHashSourceResult>({
            request: {
              source,
              algorithm,
              evidenceFile,
              hashRecordSource: "computed",
            },
          },
        );
        hashResult = persisted.hashResult;
      } else {
        hashResult = await native.hashSource<HashSourceResult>({
          source,
          algorithm,
        });
      }

      const computedAt = new Date().toISOString();
      if (current !== generation) return;
      const sourceId = hashResult.sourceId;
      const hashMap = new Map(fileHashMap());
      hashMap.set(sourceId, {
        algorithm: hashResult.algorithm,
        hash: hashResult.hash,
        verified: null,
        computedAt,
      });
      setFileHashMap(hashMap);
      onComputedHashesChanged?.();

      updateFileStatus(initialStatusKey, "hashed", 100);
      updateFileStatus(sourceId, "hashed", 100);
      setOk(`Hash computed: ${hashResult.algorithm} ${hashResult.hash.substring(0, 16)}...`);

      logAuditAction("hash_computed", {
        file: sourceId,
        filename: entry.name || getBasename(entry.entryPath) || entry.entryPath,
        algorithm: hashResult.algorithm,
        hash: hashResult.hash,
        verified: null,
        sourceId,
        sourceRef: hashResult.sourceRef,
      });

      if (getPreference("copyHashToClipboard")) {
        try {
          await navigator.clipboard.writeText(hashResult.hash);
        } catch {
          // Ignore clipboard failures
        }
      }

      return hashResult.hash;
    } catch (err) {
      if (current !== generation) return;
      const errMsg = normalizeError(err);
      log.warn(`Entry hash computation failed: ${errMsg}`);
      updateFileStatus(initialStatusKey, "error", 0, errMsg);
      setError(errMsg);
      throw err;
    } finally {
      unlisten();
    }
  };

  // ── Public API ────────────────────────────────────────────────────────

  return {
    detachProject,
    hashSingleFile,
    hashEntry,
    ...batch,
  };
}
