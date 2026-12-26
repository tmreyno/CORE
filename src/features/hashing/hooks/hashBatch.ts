// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/** Batch verification, queue controls, progress and result reconciliation. */
import { listenForJob } from "@/infrastructure/tauri/jobEvents";
import * as native from "@/features/hashing/api/native";
import { ask } from "@tauri-apps/plugin-dialog";
import { createSignal } from "solid-js";
import type { ContainerInfo } from "@/types";
import { normalizeError, formatBytes } from "@/utils";
import { getBasename } from "@/utils/pathUtils";
import { getPreference } from "@/features/settings/components/preferences";
import { logger } from "@/utils/logger";
import { dbSync } from "@/features/projects/api/useProjectDbSync";
import { isTauri } from "@/utils/platform";
import type { createHashResults } from "./hashResults";
import type { HashBatchProgress, UseHashComputationDeps } from "./useHashComputation";

const log = logger.scope("HashComputation");

export function createHashBatch(
  deps: UseHashComputationDeps,
  getGeneration: () => number,
  completion: ReturnType<typeof createHashResults>,
) {
  const {
    discoveredFiles, selectedFiles, setWorking, setOk, setError, updateFileStatus,
    updateFileStatusThrottled, selectedHashAlgorithm, fileHashMap,
  } = deps;
  const { persistHashToDb, readReferenceInfo, handleHashCompleted, clearCurrentHashes } = completion;

  // ── Batch progress tracking ───────────────────────────────────────────
  const [activeBatches, setActiveBatches] = createSignal<HashBatchProgress[]>([]);
  let batchIdCounter = 0;
  let hashingInProgress = false;

  const detachBatch = () => {
    if (activeBatches().some(b => !b.done) && isTauri) {
      void native.hashQueueStop().catch(() => {});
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
    const owner = getGeneration();
    const current = activeBatches().find(b => !b.done && b.ready && !b.stopping);
    if (!current) return;
    try {
      await native.controlQueue(action);
      updateBatch(current.id, { paused: action === "pause", stopping: action === "stop", controlError: undefined });
    } catch (err) {
      if (owner !== getGeneration()) return;
      updateBatch(current.id, { controlError: normalizeError(err) });
      setError("Could not " + action + " the hash queue. " + normalizeError(err));
    }
  };
  const pauseHashQueue = () => controlQueue("pause");
  const resumeHashQueue = () => controlQueue("resume");
  const stopHashQueue = () => controlQueue("stop");

  const verifyBatch = async (scope: "selected" | "all" | "retry", retryPath?: string): Promise<void> => {
    const current = getGeneration();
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
      if (current !== getGeneration()) { hashingInProgress = false; return; }
      if (!confirmed || files.some(file => !available.has(file.path))) {
        hashingInProgress = false;
        if (confirmed) setError("Evidence changed. Review the selection and try again.");
        return;
      }
    } catch (error) {
      hashingInProgress = false;
      if (current === getGeneration()) setError(String(error));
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
      if (current !== getGeneration()) return;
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
      if (current !== getGeneration()) return;
      updateBatch(batchId, { ready: true });
      const { drives } = e.payload;
      const parts = drives.map((d) => `${d.storageClass} @ ${d.mountPoint} (${d.concurrency} concurrent, ${d.fileCount} files)`);
      driveInfoSummary = parts.join("; ");
      log.info(`Drive detection: ${driveInfoSummary}`);
      setWorking(`# Hashing 0/${files.length} files — ${parts.map((p) => p.split(" @ ")[0]).join(", ")}`);
    }).catch(setupFailed);
    if (!unlistenDrive) return;

    if (current !== getGeneration()) { unlistenDrive(); hashingInProgress = false; return; }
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
      if (current !== getGeneration()) return;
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
      if (current !== getGeneration() || !file || terminatedFiles.has(path)) return;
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
        if (current !== getGeneration()) return;
        await Promise.all(files.slice(i, i + 4).map(async file => {
          const info = await readReferenceInfo(file);
          if (info) references.set(file.path, info);
        }));
      }
      if (current !== getGeneration()) return;
      const results = await native.batchHashWithLimits<{ path: string; algorithm: string; hash?: string; error?: string; driveKind?: string }[]>({
        files: files.map((f) => ({ path: f.path, containerType: f.container_type })),
        algorithm,
        concurrencyOverrides: hasCustomOverrides ? concurrencyOverrides : null,
      });
      console.warn(`[HASH-DIAG] batch_hash invoke returned, terminatedFiles: ${terminatedFiles.size}/${files.length}`);

      if (current !== getGeneration()) return;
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
      if (current !== getGeneration()) return;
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

  return {
    detachBatch,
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
