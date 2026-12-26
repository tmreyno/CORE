// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * @fileoverview Hash history & import management
 *
 * Manages the reactive hash-history and file-hash-map state.
 * Handles importing stored hashes from container metadata, recording
 * newly computed hashes, restoring history from saved projects, and
 * getting sorted stored-hash views.
 *
 * Extracted from useHashManager.ts to keep computation and state
 * management concerns separate.
 */

import { additionalAd1References } from "../utils/ad1References";
import { createSignal, createEffect, on, type Accessor } from "solid-js";
import type { ContainerInfo, StoredHash, DiscoveredFile } from "../types";
import { formatHashDate } from "../utils";
import {
  type HashHistoryEntry,
  type FileHashInfo,
  projectDigestAlgorithm,
  recordedComparison,
} from "../types/hash";
import { logger } from "../utils/logger";

const log = logger.scope("HashHistory");

// Re-export for external consumers
export type { FileHashInfo } from "../types/hash";

// ─── Types ──────────────────────────────────────────────────────────────────

export interface UseHashHistoryDeps {
  /** Reactive map of file path → ContainerInfo */
  fileInfoMap: Accessor<Map<string, ContainerInfo>>;
}

// A source date may be local wall time or have more than millisecond
// precision. Retain its text separately from the display-only Date.
function referenceTime(value?: string | null) {
  const raw = value?.trim() ? value : "";
  return {
    timestamp: new Date(Date.parse(raw) || 0),
    recorded: { computed_at: raw, timestamp_recorded: !!raw },
  };
}

// ─── Hook ───────────────────────────────────────────────────────────────────

export function useHashHistory(deps: UseHashHistoryDeps) {
  const { fileInfoMap } = deps;

  // ── State ─────────────────────────────────────────────────────────────

  const [fileHashMap, setFileHashMap] = createSignal<Map<string, FileHashInfo>>(new Map());
  const [hashHistory, setHashHistory] = createSignal<Map<string, HashHistoryEntry[]>>(new Map());

  // The wizard and the background reader can deliver progressively richer
  // metadata for one path. Process each new snapshot and keep both origins
  // when a stored value happens to equal a previous computation.
  const importedFiles = new Map<string, ContainerInfo>();

  function addReferences(
    history: Map<string, HashHistoryEntry[]>, filePath: string, references: readonly StoredHash[],
  ): number {
    if (!references.length) return 0;
    const existing = history.get(filePath) ?? [];
    const seen = new Set<string>();
    for (const entry of existing) {
      if (entry.source !== "stored") continue;
      const hash = entry.hash.trim().toLowerCase();
      const algorithm = projectDigestAlgorithm(entry.algorithm, hash);
      if (algorithm) seen.add(algorithm + ":" + hash);
    }
    const added: HashHistoryEntry[] = [];
    for (const ref of references) {
      const hash = ref.hash.trim().toLowerCase();
      const algorithm = projectDigestAlgorithm(ref.algorithm, hash);
      if (!algorithm) continue;
      const key = algorithm + ":" + hash;
      if (seen.has(key)) continue;
      seen.add(key);
      // Status flags in a companion log describe a different comparison.
      added.push({
        algorithm: ref.algorithm.toUpperCase(), hash, source: "stored",
        ...referenceTime(ref.timestamp),
      });
    }
    if (added.length) history.set(filePath, [...added, ...existing]);
    return added.length;
  }

  const referencesFor = (info: ContainerInfo): StoredHash[] => [
    ...(info.e01?.stored_hashes ?? []),
    ...(info.l01?.stored_hashes ?? []),
    ...additionalAd1References(info),
    ...(info.companion_log?.stored_hashes ?? []),
    ...(info.ufed?.stored_hashes ?? []),
  ];

  createEffect(on(fileInfoMap, (infoMap) => {
    let history: Map<string, HashHistoryEntry[]> | undefined;
    let added = 0;
    for (const [filePath, info] of infoMap) {
      if (importedFiles.get(filePath) === info) continue;
      importedFiles.set(filePath, info);
      const references = referencesFor(info);
      if (!references.length) continue;
      history ??= new Map(hashHistory());
      added += addReferences(history, filePath, references);
    }
    if (history && added) setHashHistory(history);
  }));

  const importStoredHashesToHistory = (filePath: string, info: ContainerInfo) => {
    const history = new Map(hashHistory());
    if (addReferences(history, filePath, referencesFor(info))) setHashHistory(history);
  };

  const importPreloadedStoredHashes = (hashMap: Map<string, StoredHash[]>) => {
    const history = new Map(hashHistory());
    let added = 0;
    for (const [filePath, storedHashes] of hashMap) {
      added += addReferences(history, filePath, storedHashes);
    }
    if (added) setHashHistory(history);
  };

  // ── recordHashToHistory ───────────────────────────────────────────────

  /**
   * Record a computed or verified hash into the per-file history.
   * If the computed hash matches a stored hash, updates the stored entry.
   */
  const recordHashToHistory = (
    file: DiscoveredFile,
    algorithm: string,
    hash: string,
    options?: {
      computedAt?: string;
      verified?: boolean | null;
      verifiedAgainst?: string;
      comparisonSource?: "stored" | "history";
    },
  ) => {
    if (!hash || hash.trim().length === 0) {
      log.warn(`recordHashToHistory: Skipping entry with empty hash for ${file.path}`);
      return;
    }

    const history = new Map(hashHistory());
    const existingHistory = history.get(file.path) ?? [];

    // If this computed hash matches a stored hash, update the stored entry
    const updatedHistory: HashHistoryEntry[] = existingHistory.map((entry): HashHistoryEntry => {
      if (
        entry.source === "stored" &&
        entry.algorithm.toUpperCase() === algorithm.toUpperCase() &&
        entry.hash.toLowerCase() === hash.toLowerCase() &&
        options?.verified === true &&
        options?.comparisonSource === "stored"
      ) {
        return {
          ...entry,
          verified: true,
          verified_against: hash,
          comparison_source: "stored",
        };
      }
      return entry;
    });

    const timestamp = options?.computedAt ? new Date(options.computedAt) : new Date();
    const isStoredVerification =
      options?.comparisonSource === "stored" &&
      options?.verified !== undefined &&
      options?.verified !== null;

    const newEntry: HashHistoryEntry = {
      algorithm,
      hash,
      timestamp,
      source: isStoredVerification && options?.verified ? "verified" : "computed",
      verified: isStoredVerification ? options?.verified ?? undefined : undefined,
      verified_against: options?.verifiedAgainst,
      comparison_source: options?.comparisonSource,
    };
    history.set(file.path, [...updatedHistory, newEntry]);
    setHashHistory(history);
  };

  // ── restoreHashHistory ────────────────────────────────────────────────

  /** Restore hash history from a loaded project. */
  const restoreHashHistory = (
    projectHashHistory: Record<string, Array<{
      algorithm: string;
      hash_value: string;
      computed_at: string;
      source?: string;
      timestamp_recorded?: boolean;
      comparison_source?: string;
      verification?: {
        result: "match" | "mismatch" | "pending";
        verified_against: string;
        verified_at: string;
      };
    }>>,
  ) => {
    const history = new Map<string, HashHistoryEntry[]>();

    for (const [filePath, hashes] of Object.entries(projectHashHistory)) {
      const validHashes = hashes.filter((h) => h.hash_value && h.hash_value.trim().length > 0);
      if (validHashes.length === 0) continue;

      const entries: HashHistoryEntry[] = validHashes.map((h) => {
        const parsed = Date.parse(h.computed_at);
        const source = h.source === "stored" || h.source === "verified" || h.source === "computed"
          ? h.source : "unknown";
        const legacyEpoch = (source === "stored" || source === "unknown") &&
          h.computed_at === "1970-01-01T00:00:00.000Z" && h.timestamp_recorded == null;
        const recordedTime = legacyEpoch || !h.computed_at?.trim() ? false : h.timestamp_recorded;
        const verification = (h.source == null || source === "computed" || source === "verified") &&
          (h.comparison_source == null || h.comparison_source === "stored")
          ? recordedComparison(h.algorithm, h.hash_value, h.verification)
          : undefined;
        // A saved comparison is an earlier observation. No evidence was
        // reread here, and a missing origin must not become a computation.
        return {
          algorithm: h.algorithm || "UNKNOWN",
          hash: h.hash_value,
          timestamp: new Date(Number.isFinite(parsed) ? parsed : 0),
          source: source !== "verified" || verification?.result === "match" ? source
            : verification?.result === "mismatch" ? "computed" : "unknown",
          comparison_source: h.comparison_source === "history" && source === "computed"
            ? "history" : h.comparison_source === "stored" && verification ? "stored" : undefined,
          recorded: { computed_at: h.computed_at, timestamp_recorded: recordedTime, verification },
          verified_against: verification?.verified_against,
        };
      });
      history.set(filePath, entries);
    }

    setHashHistory(history);
    log.debug(" Restored hash history:", history.size, "files");
  };

  // ── restoreFileHashMap ────────────────────────────────────────────────

  /** Restore computed hashes from a loaded project's evidence cache. */
  const restoreFileHashMap = (
    cachedHashes: Record<string, {
      algorithm: string;
      hash: string;
      verified?: boolean | null;
      computed_at?: string;
      verified_against?: string;
      comparison_source?: "stored" | "history";
    }>,
  ) => {
    if (!cachedHashes || Object.keys(cachedHashes).length === 0) return;

    const map = new Map<string, FileHashInfo>();
    for (const [filePath, hashInfo] of Object.entries(cachedHashes)) {
      // A saved project cannot attest that companion segments are unchanged.
      // Legacy AD1 mismatches may compare physical bytes to an FTK log.
      const historical = /\.(?:ad1|[el]x?01)$/i.test(filePath);
      map.set(filePath, {
        ...(historical ? { fromProjectCache: true } : {}),
        algorithm: hashInfo.algorithm,
        hash: hashInfo.hash,
        verified: historical ? null : hashInfo.verified,
        computedAt: hashInfo.computed_at,
        verifiedAgainst: historical ? undefined : hashInfo.verified_against,
        comparisonSource: historical ? undefined : hashInfo.comparison_source,
      });
    }
    setFileHashMap(map);
    log.debug(" Restored file hash map:", map.size, "computed hashes");
  };

  // ── clearAll ──────────────────────────────────────────────────────────

  /** Clear all hash manager state (for new project or reset). */
  const clearAll = () => {
    importedFiles.clear();
    setFileHashMap(new Map());
    setHashHistory(new Map());
    log.debug(" Cleared all state");
  };

  // ── addTransferHashesToHistory ─────────────────────────────────────────

  /** Add multiple hash entries from a transfer/export operation. */
  const addTransferHashesToHistory = (entries: HashHistoryEntry[], sourcePath?: string) => {
    if (entries.length === 0) return;

    const history = new Map(hashHistory());
    const key = sourcePath || "__transfer__";
    const existingHistory = history.get(key) ?? [];

    const newEntries = entries.filter(
      (entry) =>
        !existingHistory.some(
          (existing) =>
            existing.algorithm.toUpperCase() === entry.algorithm.toUpperCase() &&
            existing.hash.toLowerCase() === entry.hash.toLowerCase(),
        ),
    );

    if (newEntries.length > 0) {
      history.set(key, [...existingHistory, ...newEntries]);
      setHashHistory(history);
    }
  };

  // ── getAllStoredHashesSorted ───────────────────────────────────────────

  /** Get all stored hashes from container info, sorted by source then algorithm. */
  const getAllStoredHashesSorted = (info: ContainerInfo | undefined): StoredHash[] => {
    if (!info) return [];

    // Deep clone to escape SolidJS proxy
    let plainInfo: ContainerInfo;
    try {
      plainInfo = JSON.parse(JSON.stringify(info));
    } catch (err) {
      log.debug(" Failed to clone container info:", err);
      return [];
    }

    const allHashes: StoredHash[] = [];

    // E01 container hashes
    if (plainInfo.e01?.stored_hashes) {
      for (const h of plainInfo.e01.stored_hashes) {
        allHashes.push({
          algorithm: h.algorithm || "",
          hash: h.hash || "",
          verified: h.verified ?? null,
          timestamp: h.timestamp || null,
          source: h.source || "container",
        });
      }
    }

    // L01 container hashes
    if (plainInfo.l01?.stored_hashes) {
      for (const h of plainInfo.l01.stored_hashes) {
        allHashes.push({
          algorithm: h.algorithm || "",
          hash: h.hash || "",
          verified: h.verified ?? null,
          timestamp: h.timestamp || null,
          source: h.source || "container",
        });
      }
    }

    // UFED container hashes
    if (plainInfo.ufed?.stored_hashes) {
      for (const h of plainInfo.ufed.stored_hashes) {
        allHashes.push({
          algorithm: h.algorithm || "",
          hash: h.hash || "",
          verified: null,
          timestamp: (h as { timestamp?: string }).timestamp || null,
          source: "container",
          filename: h.filename || null,
        });
      }
    }

    for (const ref of additionalAd1References(plainInfo)) {
      allHashes.push({ ...ref, verified: null, source: "companion" });
    }

    // Companion log hashes
    if (plainInfo.companion_log?.stored_hashes) {
      for (const h of plainInfo.companion_log.stored_hashes) {
        allHashes.push({
          algorithm: h.algorithm || "",
          hash: h.hash || "",
          verified: h.verified ?? null,
          timestamp: h.timestamp || null,
          source: h.source || "companion",
        });
      }
    }

    return allHashes.sort((a, b) => {
      if (a.source === "container" && b.source !== "container") return -1;
      if (b.source === "container" && a.source !== "container") return 1;
      if (a.algorithm !== b.algorithm) return a.algorithm.localeCompare(b.algorithm);
      if (!a.timestamp && !b.timestamp) return 0;
      if (!a.timestamp) return 1;
      if (!b.timestamp) return -1;
      return new Date(b.timestamp).getTime() - new Date(a.timestamp).getTime();
    });
  };

  // ── Public API ────────────────────────────────────────────────────────

  return {
    // State
    fileHashMap,
    setFileHashMap,
    hashHistory,

    // Import / Restore
    importStoredHashesToHistory,
    importPreloadedStoredHashes,
    restoreHashHistory,
    restoreFileHashMap,

    // Record / Transfer
    recordHashToHistory,
    addTransferHashesToHistory,

    // Sorted view
    getAllStoredHashesSorted,

    // Reset
    clearAll,

    // Utility re-export
    formatHashDate,
  };
}

export type HashHistory = ReturnType<typeof useHashHistory>;
