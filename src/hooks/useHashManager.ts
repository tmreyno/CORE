// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * @fileoverview Hash management hook — thin orchestrator
 *
 * Composes two focused sub-modules:
 *   - useHashHistory    — state, import, restore, recording
 *   - useHashComputation — IPC-heavy single/batch/all hash operations
 *
 * The public API surface is unchanged from the monolithic version.
 */

import { createSignal } from "solid-js";
import type { DiscoveredFile } from "../types";
import type { FileManager } from "../features/evidence/hooks/useFileManager";
import { getPreference } from "../features/settings/components/preferences";
import { HASH_ALGORITHMS, HASH_ALGORITHM_MAP, type HashAlgorithmName } from "../types/hash";
import { useHashHistory } from "./useHashHistory";
import { useHashComputation } from "./useHashComputation";
import { logger } from "../utils/logger";

const log = logger.scope("HashManager");

// Re-export FileHashInfo for external consumers
export type { FileHashInfo } from "../types/hash";

// ─── Helpers ────────────────────────────────────────────────────────────────

/** Read the default hash algorithm from user preferences. */
function getInitialHashAlgorithm(): HashAlgorithmName {
  const pref = getPreference("defaultHashAlgorithm");
  return HASH_ALGORITHM_MAP[pref] || HASH_ALGORITHMS.SHA256;
}

// ─── Hook ───────────────────────────────────────────────────────────────────

export function useHashManager(fileManager: FileManager, onComputedHashesChanged?: () => void) {
  log.debug("Hook initialized");

  // Algorithm signal — owned here, shared with both sub-modules
  const [selectedHashAlgorithm, setSelectedHashAlgorithm] = createSignal<HashAlgorithmName>(getInitialHashAlgorithm());

  // ── Sub-module: Hash History (state + import + restore) ────────────────
  const history = useHashHistory({
    fileInfoMap: fileManager.fileInfoMap,
  });

  // ── Sub-module: Hash Computation (single / batch / all) ────────────────
  // Metadata reads and progress events can replace the row status. Keep the
  // last verification failure available to the report until retry or close.
  const [verificationErrors, setVerificationErrors] = createSignal(
    new Map<string, { status: "error"; error: string }>(),
  );
  const computation = useHashComputation({
    // FileManager deps
    discoveredFiles: fileManager.discoveredFiles,
    selectedFiles: fileManager.selectedFiles,
    setSelectedFiles: fileManager.setSelectedFiles,
    fileInfoMap: fileManager.fileInfoMap,
    setWorking: fileManager.setWorking,
    setOk: fileManager.setOk,
    setError: fileManager.setError,
    updateFileStatus: (path, status, progress, error, ...chunks) => {
      const failed = status === "error" && error;
      if (failed || verificationErrors().has(path)) {
        const next = new Map(verificationErrors());
        if (failed) next.set(path, { status: "error", error: failed });
        else next.delete(path);
        setVerificationErrors(next);
      }
      fileManager.updateFileStatus(path, status, progress, error, ...chunks);
    },
    updateFileStatusThrottled: fileManager.updateFileStatusThrottled,
    loadFileInfo: fileManager.loadFileInfo,

    // Hash history deps
    selectedHashAlgorithm,
    onComputedHashesChanged,
    fileHashMap: history.fileHashMap,
    setFileHashMap: history.setFileHashMap,
    hashHistory: history.hashHistory,
    recordHashToHistory: history.recordHashToHistory,
  });

  // An unchanged first path can now point to a different collection of parts.
  // Retain historical comparisons, but require fresh verification for current reports.
  const invalidateChangedImages = (before: DiscoveredFile[], after: DiscoveredFile[]) => {
    const previous = new Map(before.map(file => [file.path, file]));
    const hashes = new Map(history.fileHashMap());
    const errors = new Map(verificationErrors());
    const current = new Set(after.map(file => file.path));
    for (const path of previous.keys()) {
      if (current.has(path)) continue;
      hashes.delete(path);
      errors.delete(path);
    }
    for (const file of after) {
      const old = previous.get(file.path);
      if (old && old.size === file.size && old.segment_count === file.segment_count &&
          old.segment_revision === file.segment_revision && old.modified === file.modified) continue;
      hashes.delete(file.path);
      errors.delete(file.path);
    }
    history.setFileHashMap(hashes);
    setVerificationErrors(errors);
  };

  // ── clearAll (needs algorithm reset + history clear) ───────────────────
  const clearAll = () => {
    computation.detachProject();
    history.clearAll();
    setVerificationErrors(new Map());
    setSelectedHashAlgorithm(HASH_ALGORITHMS.SHA256);
    log.debug(" Cleared all state");
  };

  // ── Public API (unchanged surface) ────────────────────────────────────

  return {
    // State
    verificationErrors,
    invalidateChangedImages,
    selectedHashAlgorithm,
    setSelectedHashAlgorithm,
    fileHashMap: history.fileHashMap,
    setFileHashMap: history.setFileHashMap,
    hashHistory: history.hashHistory,

    // Actions — computation
    hashSingleFile: computation.hashSingleFile,
    hashEntry: computation.hashEntry,
    retryVerification: computation.retryVerification,
    hashSelectedFiles: computation.hashSelectedFiles,
    hashAllFiles: computation.hashAllFiles,

    // Batch progress & queue control
    activeBatches: computation.activeBatches,
    pauseHashQueue: computation.pauseHashQueue,
    resumeHashQueue: computation.resumeHashQueue,
    stopHashQueue: computation.stopHashQueue,

    // Actions — history
    importStoredHashesToHistory: history.importStoredHashesToHistory,
    importPreloadedStoredHashes: history.importPreloadedStoredHashes,
    addTransferHashesToHistory: history.addTransferHashesToHistory,
    restoreHashHistory: history.restoreHashHistory,
    restoreFileHashMap: history.restoreFileHashMap,
    clearAll,

    // Helpers
    getAllStoredHashesSorted: history.getAllStoredHashesSorted,
    formatHashDate: history.formatHashDate,
    recordHashToHistory: history.recordHashToHistory,
  };
}

export type HashManager = ReturnType<typeof useHashManager>;
