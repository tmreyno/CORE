// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * useSearchIndex — manages the Tantivy search index lifecycle.
 *
 * - Opens index when a project is opened
 * - Indexes discovered containers (metadata-only by default)
 * - Closes index when the project is closed
 * - Provides indexing progress and stats
 */

import { createSignal, createEffect, createMemo, on, onCleanup } from "solid-js";
import {
  openSearchIndex,
  closeSearchIndex,
  controlSearchIndex,
  indexContainer,
  indexAllContainers,
  rebuildSearchIndex,
  getSearchIndexStats,
  onIndexProgress,
  type IndexStats,
  type IndexProgress,
} from "../api/search";
import { logger } from "../utils/logger";
import { isTauri } from "../utils/platform";

const log = logger.scope("SearchIndex");

export interface UseSearchIndexDeps {
  /** Whether a project is currently open */
  hasProject: () => boolean;
  /** The .cffx project file path (null when no project) */
  projectPath: () => string | null;
  /** Discovered evidence file paths */
  discoveredFilePaths: () => string[];
  scanningEvidence?: () => boolean;
  scanSucceeded?: () => boolean;
}

export function useSearchIndex(deps: UseSearchIndexDeps) {
  const [indexReady, setIndexReady] = createSignal(false);
  const [indexError, setIndexError] = createSignal("");
  const [opening, setOpening] = createSignal(false);
  const [paused, setPaused] = createSignal(false);
  const [stopping, setStopping] = createSignal(false);
  const [changing, setChanging] = createSignal(false);
  const [controlError, setControlError] = createSignal("");
  let job = 0;
  const resetControls = () => {
    ++job;
    setPaused(false);
    setStopping(false);
    setChanging(false);
    setControlError("");
  };
  const [indexing, setIndexing] = createSignal(false);
  const [indexProgress, setIndexProgress] = createSignal<IndexProgress | null>(null);
  const [stats, setStats] = createSignal<IndexStats | null>(null);

  const searchAvailable = () => isTauri;

  // A project can gain a path on first save or change paths during Save As
  // without ever transitioning through hasProject() === false.
  const ffxdbPath = createMemo(() => {
    const path = deps.hasProject() && deps.projectPath();
    return path ? path.replace(/(?:\.cffx)?$/i, ".ffxdb") : null;
  });

  let lastInventory = "";
  let rescanPending = false;
  let wantsContent = false;
  const unreadable = () => stats()?.coverage?.counts?.unreadable ?? 0;
  const shouldIndexContent = () =>
    wantsContent || !!stats()?.checkpointFiles || (stats()?.contentRequested ?? (!!stats()?.contentIndexedDocs || unreadable() > 0));
  const restoreReadWarning = () => {
    const count = unreadable();
    if (count && !indexError()) {
      const entries = count === 1 ? "1 entry" : `${count.toLocaleString()} entries`;
      setIndexError(`Partial index. Could not read content for ${entries}. Retry indexing to check again.`);
    }
  };
  let binding = 0;
  let opened = false;
  let transition = Promise.resolve();

  const bindIndex = (dbPath: string | null) => {
    const current = ++binding;
    resetControls();
    lastInventory = "";
    rescanPending = false;
    wantsContent = false;
    setIndexError("");
    setOpening(!!dbPath && searchAvailable());
    setIndexReady(false);
    setIndexing(false);
    setStats(null);
    setIndexProgress(null);
    if (!searchAvailable()) return;

    // Tauri stores one index per window. Serialize native operations so a
    // slow open cannot replace a newer index or reopen a closed project.
    transition = transition.then(async () => {
      if (current !== binding) return;
      if (opened) {
        await closeSearchIndex();
        opened = false;
      }
      if (!dbPath || current !== binding) return;
      const next = await openSearchIndex(dbPath);
      opened = true;
      if (current !== binding) return;
      setStats(next);
      restoreReadWarning();
      setIndexReady(true);
      log.info(`Search index opened: ${next.numDocs} docs, ${next.numSegments} segments`);
    }).catch((err) => {
      if (current === binding) setIndexError("Could not open the evidence index. Search coverage is limited.");
      log.warn("Failed to switch search index:", err);
    }).finally(() => {
      if (current === binding) setOpening(false);
    });
  };
  createEffect(on(ffxdbPath, bindIndex));

  // A restored part changes neither the container path nor the number of images.
  // Ignore partial streaming batches and queue the final inventory behind active work.
  createEffect(on(
    () => [indexReady(), deps.scanningEvidence?.(), deps.discoveredFilePaths(), indexing()] as const,
    ([ready, scanning, paths, busy]) => {
      if (scanning) {
        rescanPending = true;
        return;
      }
      if (!ready || !searchAvailable() || busy) return;
      // A completed empty scan must remove old hits. An initial empty list
      // during project restore, or a failed scan, must preserve the index.
      const rescanned = rescanPending;
      rescanPending = false;
      if (rescanned && deps.scanSucceeded?.() === false) return;
      if (!rescanned && !paths.length) return;
      const inventory = JSON.stringify(paths);
      if (!rescanned && inventory === lastInventory) return;
      lastInventory = inventory;
      const content = shouldIndexContent();
      // A rescan can restore a missing segment without changing any primary path.
      // Refresh metadata counts too, but avoid reading every document again on reopen.
      void runIndex(() => indexAllContainers(paths, content), content, rescanned);
    }
  ));

  // --- Listen for indexing progress events ---
  const listen = onIndexProgress((progress) => {
    if (!indexReady()) return;
    setIndexProgress(progress);
    // A terminal progress event can arrive before the command's error or stats.
    // Only the command that started this work may release the busy state.
  });
  onCleanup(() => {
    bindIndex(null);
    void listen.then((unlisten) => unlisten());
  });

  // --- Public API ---

  const control = async (action: "pause" | "resume" | "cancel") => {
    if (!indexing() || changing() || stopping()) return;
    const current = job;
    setChanging(true);
    setControlError("");
    try {
      await controlSearchIndex(action);
      if (current !== job) return;
      setPaused(action === "pause");
      setStopping(action === "cancel");
    } catch (err) {
      if (current === job) setControlError(String(err));
    } finally {
      if (current === job) setChanging(false);
    }
  };

  const runIndex = async (command: () => Promise<unknown>, includeContent: boolean, refresh = false) => {
    if (!searchAvailable() || !indexReady() || indexing()) return;
    const current = binding;
    resetControls();
    wantsContent ||= includeContent;
    setIndexError("");
    setIndexProgress(null);
    setIndexing(true);
    refresh ||= includeContent;
    let stopped = false;
    try {
      const count = await command();
      // Only an explicit inventory hit can skip the second stats pass. A
      // replacement with the same entry count can have different coverage.
      if (count === null) refresh = !stats();
      else if (typeof count === "number") refresh = true;
    } catch (err) {
      // An interrupted or failed rebuild may already have committed changes.
      refresh = true;
      if (String(err).includes("Indexing cancelled")) {
        stopped = true;
        return;
      }
      log.warn("Evidence indexing failed:", err);
      const message = String(err);
      if (current === binding) {
        setIndexError(message.startsWith("Partial index.") || message.startsWith("Evidence changed during indexing.")
          || message.startsWith("Inconsistent search records.")
          ? message : "Indexing failed. Check evidence access and retry.");
      }
    } finally {
      if (current === binding && refresh) await refreshStats();
      if (current === binding) {
        if (stopped && !indexError()) {
          setIndexError(stats()?.coverage?.inventoryRecorded
            ? "Indexing stopped. The previous search index is still available. Retry to finish indexing."
            : "Indexing stopped. Results may be incomplete. Retry to rebuild coverage.");
        }
        if (stopped && stats()?.checkpointFiles) {
          setIndexError(`Indexing stopped. Saved extraction work for ${stats()!.checkpointFiles!.toLocaleString()} files. Retry or reopen to resume after checking the evidence.`);
        }
        restoreReadWarning();
        resetControls();
        setIndexing(false);
      }
    }
  };

  const indexSingleContainer = (containerPath: string, includeContent = false) =>
    runIndex(() => indexContainer(containerPath, includeContent), includeContent, true);

  const indexAllDiscovered = async (includeContent = false) => {
    const paths = deps.discoveredFilePaths();
    if (paths.length) await runIndex(() => indexAllContainers(paths, includeContent), includeContent);
  };

  const rebuildIndex = async (includeContent = false) => {
    const paths = deps.discoveredFilePaths();
    if (paths.length) await runIndex(() => rebuildSearchIndex(paths, includeContent), includeContent, true);
  };

  /**
   * Refresh stats from the index.
   */
  const refreshStats = async () => {
    if (!searchAvailable()) return;
    if (!indexReady()) return;
    const current = binding;
    try {
      const s = await getSearchIndexStats();
      if (current === binding) setStats(s);
    } catch {
      if (current === binding) {
        setStats(null);
        setIndexError(previous => previous || "Search coverage could not be refreshed. Retry indexing before relying on results.");
      }
    }
  };

  const retry = () => {
    if (indexing() || opening() || deps.scanningEvidence?.()) return;
    if (!indexReady()) return bindIndex(ffxdbPath());
    const paths = deps.discoveredFilePaths();
    if (!paths.length && deps.scanSucceeded?.() === false) return;
    const content = shouldIndexContent();
    // An explicit retry must bypass both inventory reuse and a failed
    // selective upgrade, even when the old inventory is unconfirmed.
    if (paths.length) return rebuildIndex(content);
    return runIndex(() => indexAllContainers(paths, content), content, true);
  };

  return {
    paused, stopping, changing, controlError, control, retry,
    /** Whether the search index is open and ready for queries */
    indexReady,
    opening,
    indexError,
    /** Whether indexing is currently in progress */
    indexing,
    /** Current indexing progress (null when not indexing) */
    indexProgress,
    /** Index statistics (null when no index) */
    stats,
    /** Index a single container */
    indexSingleContainer,
    /** Index all discovered containers */
    indexAllDiscovered,
    /** Rebuild the entire index */
    rebuildIndex,
    /** Refresh index stats */
    refreshStats,
  };
}
