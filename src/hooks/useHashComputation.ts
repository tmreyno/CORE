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

import { listenForJob } from "../api/jobEvents";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ask } from "@tauri-apps/plugin-dialog";
import { createSignal, type Accessor, type Setter } from "solid-js";
import type { ContainerInfo, DiscoveredFile } from "../types";
import type { HashSourceResult, ProjectDbEvidenceFile, ProjectDbHashSourceResult } from "../api/commands";
import type { SelectedEntry } from "../components/EvidenceTree/types";
import { normalizeError, formatBytes } from "../utils";
import { logAuditAction } from "../utils/telemetry";
import { getBasename } from "../utils/pathUtils";
import { getPreference } from "../components/preferences";
import { hashContainer, collectStoredHashes, determineVerification } from "./hashUtils";
import type { HashAlgorithmName, HashHistoryEntry, FileHashInfo } from "../types/hash";
import { logger } from "../utils/logger";
import { generateId } from "../types/project";
import { dbSync } from "./project/useProjectDbSync";
import { buildLocalFileHashSourceFields } from "../utils/hashSourceIdentity";
import { buildEvidenceSourceInput } from "../components/evidenceSourceInput";
import { isTauri } from "../utils/platform";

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
    discoveredFiles,
    selectedFiles,
    fileInfoMap,
    setWorking,
    setOk,
    setError,
    updateFileStatus,
    updateFileStatusThrottled,
    // loadFileInfo intentionally not used — see note in hashSelectedFiles
    selectedHashAlgorithm,
    fileHashMap,
    setFileHashMap,
    onComputedHashesChanged,
    hashHistory,
    recordHashToHistory,
  } = deps;

  // ── Batch progress tracking ───────────────────────────────────────────
  const [activeBatches, setActiveBatches] = createSignal<HashBatchProgress[]>([]);
  let batchIdCounter = 0;
  let hashingInProgress = false;
  let generation = 0;
  // Closing a case detaches UI listeners immediately. In-flight reads may
  // finish, but their callbacks must never update the next project.
  const detachProject = () => {
    generation++;
    if (activeBatches().some(b => !b.done) && isTauri) {
      void invoke("hash_queue_stop").catch(() => {});
    }
    setActiveBatches([]);
  };

  const updateBatch = (id: string, update: Partial<HashBatchProgress>) => {
    setActiveBatches((prev) =>
      prev.map((b) => (b.id === id ? { ...b, ...update } : b)),
    );
  };

  const removeBatch = (id: string) => {
    setActiveBatches((prev) => prev.filter((b) => b.id !== id));
  };

  const controlQueue = async (action: "pause" | "resume" | "stop") => {
    const owner = generation;
    const current = activeBatches().find(b => !b.done && b.ready && !b.stopping);
    if (!current) return;
    try {
      await invoke("hash_queue_" + action);
      updateBatch(current.id, { paused: action === "pause", stopping: action === "stop", controlError: undefined });
    } catch (err) {
      if (owner !== generation) return;
      updateBatch(current.id, { controlError: normalizeError(err) });
      setError("Could not " + action + " the hash queue. " + normalizeError(err));
    }
  };
  const pauseHashQueue = () => controlQueue("pause");
  const resumeHashQueue = () => controlQueue("resume");
  const stopHashQueue = () => controlQueue("stop");

  // ── Shared DB persistence ─────────────────────────────────────────────

  /**
   * Persist a hash result (and optional verification) to the .ffxdb database.
   * Fire-and-forget — errors are logged but don't break the hash flow.
   */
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

    const owner = generation;
    const hashRecordId = generateId();
    try {
      await invoke("project_db_insert_hash", {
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

      if (owner !== generation) return;
      if (comparisonSource === "stored" && verified !== null && verifiedAgainst) {
        await invoke("project_db_insert_verification", {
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
      const info = await invoke<ContainerInfo>("logical_info_fast", { inputPath: file.path });
      if (requireFresh && !info) throw new Error("Reference metadata unavailable.");
      return info;
    } catch (error) {
      log.warn("Could not read reference hashes", error);
      if (requireFresh || isAd1) throw error;
      return cached;
    }
  };

  // ── Shared completion handler ─────────────────────────────────────────

  /**
   * Process a completed hash result: verify against stored hashes,
   * update state, record to history, persist to DB, and audit log.
   *
   * Used by both hashSingleFile and the batch event handler.
   */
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
      const projectDbOpen = await invoke<boolean>("project_db_is_open").catch(() => false);
      if (current !== generation) return;
      let hashResult: HashSourceResult;

      if (projectDbOpen) {
        const persisted = await invoke<ProjectDbHashSourceResult>(
          "project_db_hash_source_and_insert",
          {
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
        hashResult = await invoke<HashSourceResult>("hash_source", {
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

  // ── hashSelectedFiles ─────────────────────────────────────────────────

  const verifyBatch = async (scope: "selected" | "all" | "retry", retryPath?: string): Promise<void> => {
    const current = generation;
    // Prevent concurrent invocations — two listeners on the same events
    // causes duplicate completion handling, double-counting, and race conditions.
    if (hashingInProgress) {
      setError("A verification batch is still finishing. Try again when it completes.");
      log.warn("hashSelectedFiles already in progress — ignoring duplicate call");
      return;
    }

    const files = discoveredFiles().filter((f) => scope === "retry" ? f.path === retryPath : scope === "all" || selectedFiles().has(f.path));
    if (!files.length) {
      setError("No files selected");
      return;
    }

    if (!isTauri) {
      setError("Batch hashing is available in the desktop app.");
      return;
    }

    const algorithm = selectedHashAlgorithm();
    const total = discoveredFiles().length;
    hashingInProgress = true;
    try {
      const confirmed = await ask(
        `Verify ${scope === "all" ? "all" : scope === "retry" ? "this" : "selected"} evidence with ${algorithm}?\n\n${files.length} of ${total} containers • ${formatBytes(files.reduce((sum, file) => sum + file.size, 0))}\n${files.slice(0, 4).map(file => file.path).join("\n")}${files.length > 4 ? "\n…" : ""}\n\nOnly a match against a stored digest confirms verification. Your selection will stay unchanged.`,
        { title: "Confirm verification scope", kind: "info", okLabel: "Verify", cancelLabel: "Cancel" },
      );
      const available = new Set(discoveredFiles().map(file => file.path));
      if (current !== generation) { hashingInProgress = false; return; }
      if (!confirmed || files.some(file => !available.has(file.path))) {
        hashingInProgress = false;
        if (confirmed) setError("Evidence changed. Review the selection and try again.");
        return;
      }
    } catch (error) {
      hashingInProgress = false;
      if (current === generation) setError(String(error));
      return;
    }
    log.debug(`hashSelectedFiles starting with ${files.length} files`);

    // Create a batch progress entry
    const batchId = `batch-${++batchIdCounter}-${Date.now()}`;
    setActiveBatches((prev) => [
      ...prev,
      { id: batchId, algorithm, totalFiles: files.length, completedFiles: 0, percent: 0, paused: false, done: false },
    ]);

    const batchFiles = new Map(files.map(file => [file.path, file]));
    clearCurrentHashes(batchFiles.keys());
    // Set all selected files to hashing status immediately
    files.forEach((f) => updateFileStatus(f.path, "hashing", 0));
    setWorking(`# Hashing 0/${files.length} files...`);

    // If the event bridge fails, release the batch so the examiner can retry.
    const setupFailed = (error: unknown) => {
      hashingInProgress = false;
      removeBatch(batchId);
      if (current !== generation) return;
      const message = "Could not start verification. " + normalizeError(error);
      files.forEach(file => updateFileStatus(file.path, "error", 0, message));
      setError(message);
    };

    // Listen for drive detection results (emitted before hashing starts)
    let driveInfoSummary = "";
    const unlistenDrive = await listenForJob<{
      drives: Array<{ mountPoint: string; storageClass: string; concurrency: number; fileCount: number }>;
      totalFiles: number;
    }>("batch-drive-info", (e) => {
      if (current !== generation) return;
      updateBatch(batchId, { ready: true });
      const { drives } = e.payload;
      const parts = drives.map((d) => `${d.storageClass} @ ${d.mountPoint} (${d.concurrency} concurrent, ${d.fileCount} files)`);
      driveInfoSummary = parts.join("; ");
      log.info(`Drive detection: ${driveInfoSummary}`);
      setWorking(`# Hashing 0/${files.length} files — ${parts.map((p) => p.split(" @ ")[0]).join(", ")}`);
    }).catch(setupFailed);
    if (!unlistenDrive) return;

    if (current !== generation) { unlistenDrive(); hashingInProgress = false; return; }
    // Ensure all files have evidence_file records in .ffxdb before hashing.
    // This prevents FOREIGN KEY constraint failures when persisting hash results.
    // Uses fire-and-forget dbSync (lightweight IPC, no heavy I/O).
    const now = new Date().toISOString();
    for (const file of files) {
      dbSync.upsertEvidenceFile({
        id: file.path,
        path: file.path,
        filename: file.filename,
        containerType: file.container_type,
        totalSize: file.size,
        segmentCount: file.segment_count ?? 1,
        discoveredAt: now,
      });
    }

    // Read lightweight headers only, with bounded concurrency for external drives.
    const references = new Map<string, ContainerInfo>();

    // Track completed files for immediate UI updates
    let completedCount = 0;

    // Throttle status bar updates — at most once per 250ms to avoid UI jank
    let _lastStatusUpdate = 0;
    const throttledSetWorking = (msg: string) => {
      const now = Date.now();
      if (now - _lastStatusUpdate >= 250) {
        _lastStatusUpdate = now;
        setWorking(msg);
      }
    };

    // Track per-file chunk progress for smooth overall progress.
    // With parallel hashing (num_cpus files at once), multiple files
    // emit independent progress events. This map captures each file's
    // chunk-level percent so the overall bar reflects real progress
    // even when hashing a single large file.
    const activeFilePercents = new Map<string, number>();
    // Track which files have received a terminal event (completed or error)
    const terminatedFiles = new Set<string>();

    const computeOverallPercent = () => {
      let activeSum = 0;
      for (const p of activeFilePercents.values()) activeSum += p;
      // Do not display the next whole percent before it has been reached.
      return Math.min(100, Math.floor((completedCount * 100 + activeSum) / files.length));
    };

    // ── Throttled progress UI updates ──────────────────────────────────
    // Buffer per-file progress events and flush to the UI at most every 200ms.
    // This avoids creating a new Map per event when many files hash in parallel.
    const pendingProgress = new Map<string, number>();
    let progressFlushTimer: ReturnType<typeof setTimeout> | null = null;

    const flushProgress = () => {
      progressFlushTimer = null;
      if (current !== generation) return;
      if (pendingProgress.size === 0) return;
      for (const [p, percent] of pendingProgress) {
        updateFileStatusThrottled(p, "hashing", percent);
      }
      pendingProgress.clear();
    };

    const scheduleProgressFlush = () => {
      if (!progressFlushTimer) {
        progressFlushTimer = setTimeout(flushProgress, 200);
      }
    };

    // Listen for batch progress events
    const unlisten = await listenForJob<{
      path: string;
      status: string;
      percent: number;
      filesCompleted: number;
      filesTotal: number;
      chunksProcessed?: number;
      chunksTotal?: number;
      hash?: string;
      algorithm?: string;
      error?: string;
    }>("batch-progress", (e) => {
      const {
        path,
        status,
        percent,
        filesCompleted: _fc,
        filesTotal: _ft,
        hash,
        algorithm,
        error,
      } = e.payload;

      const file = batchFiles.get(path);
      if (current !== generation || !file || terminatedFiles.has(path)) return;
      if (status === "completed" || status === "error") pendingProgress.delete(path);
      if (status === "progress" || status === "started") {
        // Buffer progress events for batched UI update
        pendingProgress.set(path, percent);
        activeFilePercents.set(path, percent);
        scheduleProgressFlush();
        updateBatch(batchId, { percent: computeOverallPercent() });
      } else if (status === "completed" && hash && algorithm) {
        console.warn(`[HASH-DIAG] batch completed: path=${path}, hash=${hash.substring(0, 16)}..., algo=${algorithm}, fileFound=${!!file}, container_type=${file?.container_type}`);

        // Use shared completion handler (verify + audit)
        const { computedAt, verified, verifiedAgainst, comparisonSource } = handleHashCompleted(path, hash, algorithm, file, references.get(path));

        void persistHashToDb(
          path,
          algorithm,
          hash,
          computedAt,
          verified,
          verifiedAgainst,
          comparisonSource,
        );

        completedCount++;
        activeFilePercents.delete(path);
        terminatedFiles.add(path);

        log.debug(`File completed: ${path}, completedCount=${completedCount}/${files.length}`);

        // Update status with local count
        setWorking(`# Hashing ${completedCount}/${files.length} files completed`);
        updateBatch(batchId, {
          completedFiles: completedCount,
          percent: computeOverallPercent(),
        });
      } else if (status === "error") {
        console.warn(`[HASH-DIAG] batch error: path=${path}, error=${error}`);
        updateFileStatus(path, "error", 0, error || "Unknown error");
        completedCount++;
        activeFilePercents.delete(path);
        terminatedFiles.add(path);
        log.debug(`File error: ${path}, completedCount=${completedCount}/${files.length}`);
        setWorking(`# Hashing ${completedCount}/${files.length} files (1 error)`);
        updateBatch(batchId, {
          completedFiles: completedCount,
          percent: computeOverallPercent(),
        });
      }

      // An EWF heartbeat can precede the first decoded byte while the reader
      // checks the container. Never infer media bytes from stored segment sizes.
      if (status === "progress" || status === "started") {
        const checking = percent === 0 && /e01|ex01|ewf|encase|l01|lx01/i.test(file.container_type);
        const measured = percent > 0 && percent < 1 ? "less than 1%" : `${Math.floor(percent)}%`;
        const task = checking ? `Checking container ${getBasename(path)}` : `Hashing ${getBasename(path)} · ${measured}`;
        throttledSetWorking(`${task} · ${completedCount}/${files.length} finished`);
      }
    }).catch(setupFailed);
    if (!unlisten) { unlistenDrive(); return; }

    try {
      // Build per-storage-class concurrency overrides from user preferences.
      // Keys match StorageClass::key() in hash.rs. Value 0 = auto (backend default).
      const concurrencyOverrides: Record<string, number> = {
        nvme: getPreference("hashConcurrencyNvme"),
        ssd: getPreference("hashConcurrencySsd"),
        raid: getPreference("hashConcurrencyRaid"),
        hdd: getPreference("hashConcurrencyHdd"),
        removable: getPreference("hashConcurrencyRemovable"),
        network: getPreference("hashConcurrencyNetwork"),
      };
      // Only send overrides if at least one is non-zero (user customized)
      const hasCustomOverrides = Object.values(concurrencyOverrides).some((v) => v > 0);

      console.warn(`[HASH-DIAG] invoking batch_hash with ${files.length} files:`, files.map(f => ({ path: f.path, ct: f.container_type })));
      for (let i = 0; i < files.length; i += 4) {
        if (current !== generation) return;
        await Promise.all(files.slice(i, i + 4).map(async file => {
          const info = await readReferenceInfo(file);
          if (info) references.set(file.path, info);
        }));
      }
      if (current !== generation) return;
      const results = await invoke<{ path: string; algorithm: string; hash?: string; error?: string; driveKind?: string }[]>("batch_hash", {
        files: files.map((f) => ({ path: f.path, containerType: f.container_type })),
        algorithm,
        concurrencyOverrides: hasCustomOverrides ? concurrencyOverrides : null,
      });
      console.warn(`[HASH-DIAG] batch_hash invoke returned, terminatedFiles: ${terminatedFiles.size}/${files.length}`);

      if (current !== generation) return;
      // Require agreement between this invocation and the completion event.
      const returned = new Map(results.map((result) => [result.path, result]));
      const hashMap = fileHashMap();
      let completed = 0;
      let verifiedCountFinal = 0;
      let failedCountFinal = 0;
      let cancelled = 0;
      const failures: string[] = [];
      let noStoredCount = 0;
      let repeatMatchCountFinal = 0;
      const invalid = new Set<string>();
      for (const file of files) {
        const result = returned.get(file.path);
        const hash = hashMap.get(file.path);
        if (result?.error === "Cancelled before verification started") {
          cancelled++;
          updateFileStatus(file.path, "idle", 0);
          continue;
        }
        if (!terminatedFiles.has(file.path) || result?.error || !result?.hash || !hash ||
            result.hash !== hash.hash || result.algorithm !== hash.algorithm) {
          invalid.add(file.path);
          failures.push(`${file.filename} — ${result?.error || "Hash operation did not complete"}`);
          updateFileStatus(file.path, "error", 0, result?.error || "Hash operation did not complete");
          failedCountFinal++;
          continue;
        }
        completed++;
        if (hash.verified === true) verifiedCountFinal++;
        else if (hash.verified === false) {
          failedCountFinal++;
          failures.push(`${file.filename} — ${hash.algorithm} mismatch`);
        }
        else if (hash.comparisonSource === "history") repeatMatchCountFinal++;
        else noStoredCount++;
      }
      if (invalid.size) clearCurrentHashes(invalid);

      let statusMsg = `Hashed ${completed}/${files.length} files`;
      if (verifiedCountFinal > 0 || failedCountFinal > 0 || repeatMatchCountFinal > 0) {
        const parts: string[] = [];
        if (verifiedCountFinal > 0) parts.push(`✓ ${verifiedCountFinal} verified`);
        if (failedCountFinal > 0) parts.push(`✗ ${failedCountFinal} FAILED`);
        if (repeatMatchCountFinal > 0) parts.push(`${repeatMatchCountFinal} repeat match`);
        if (noStoredCount > 0) parts.push(`${noStoredCount} no stored hash`);
        statusMsg += ` • ${parts.join(", ")}`;
      }

      if (cancelled) statusMsg += ` • ${cancelled} cancelled before starting`;
      if (failedCountFinal > 0) {
        const unavailable = invalid.size;
        const mismatched = failedCountFinal - unavailable;
        const summary = [
          `Checked ${files.length - cancelled} files`, cancelled ? `${cancelled} cancelled` : "", `${verifiedCountFinal} verified`,
          mismatched ? `${mismatched} mismatched` : "",
          unavailable ? `${unavailable} could not be hashed` : "",
          noStoredCount ? `${noStoredCount} without reference` : "",
          repeatMatchCountFinal ? `${repeatMatchCountFinal} repeat matches` : "",
        ].filter(Boolean).join(" • ");
        setError([summary, ...failures.slice(0, 4)].join(" • "));
      } else {
        setOk(statusMsg);
      }
    } catch (err) {
      if (current !== generation) return;
      clearCurrentHashes(batchFiles.keys());
      setError(normalizeError(err));
      files.forEach((f) => updateFileStatus(f.path, "error", 0, normalizeError(err)));
    } finally {
      hashingInProgress = false;
      unlisten();
      unlistenDrive();
      // Late progress must not overwrite a terminal error.
      pendingProgress.clear();
      if (progressFlushTimer) {
        clearTimeout(progressFlushTimer);
        progressFlushTimer = null;
      }
      // Remove completed batch after a short delay so the user sees 100%
      updateBatch(batchId, { done: true, percent: 100, completedFiles: files.length });
      setTimeout(() => removeBatch(batchId), 3000);
    }
  };

  // ── hashAllFiles ──────────────────────────────────────────────────────

  const hashAllFiles = async (): Promise<void> => {
    const files = discoveredFiles();
    if (!files.length) {
      setError("No files discovered");
      return;
    }
    await verifyBatch("all");
  };

  // ── Public API ────────────────────────────────────────────────────────

  return {
    detachProject,
    hashSingleFile,
    hashEntry,
    retryVerification: (path: string) => verifyBatch("retry", path),
    hashSelectedFiles: () => verifyBatch("selected"),
    hashAllFiles,
    // Batch progress
    activeBatches,
    pauseHashQueue,
    resumeHashQueue,
    stopHashQueue,
  };
}
