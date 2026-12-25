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
}

export function useSearchIndex(deps: UseSearchIndexDeps) {
  const [indexReady, setIndexReady] = createSignal(false);
  const [indexError, setIndexError] = createSignal("");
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

  let lastIndexedCount = 0;
  let binding = 0;
  let opened = false;
  let transition = Promise.resolve();

  const bindIndex = (dbPath: string | null) => {
    const current = ++binding;
    lastIndexedCount = 0;
    setIndexError("");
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
      setIndexReady(true);
      log.info(`Search index opened: ${next.numDocs} docs, ${next.numSegments} segments`);
    }).catch((err) => {
      log.warn("Failed to switch search index:", err);
    });
  };
  createEffect(on(ffxdbPath, bindIndex));

  // --- Auto-index when new files appear and index is ready ---
  createEffect(on(
    () => [indexReady(), deps.discoveredFilePaths().length] as const,
    ([ready, fileCount]) => {
      if (ready && fileCount > 0 && fileCount !== lastIndexedCount && !indexing()) {
        if (!searchAvailable()) {
          return;
        }

        lastIndexedCount = fileCount;
        // A metadata-only pass would discard previously indexed content.
        void indexAllDiscovered((stats()?.contentIndexedDocs ?? 0) > 0);
      }
    }
  ));

  // --- Listen for indexing progress events ---
  const listen = onIndexProgress((progress) => {
    if (!indexReady()) return;
    setIndexProgress(progress);
    if (progress.phase === "done") {
      setIndexing(false);
      void refreshStats();
    }
  });
  onCleanup(() => {
    bindIndex(null);
    void listen.then((unlisten) => unlisten());
  });

  // --- Public API ---

  /**
   * Index a single container (metadata only by default).
   * Call this after a container is loaded.
   */
  const indexSingleContainer = async (containerPath: string, includeContent = false) => {
    if (!searchAvailable()) return;
    if (!indexReady()) return;
    const current = binding;
    try {
      setIndexing(true);
      await indexContainer(containerPath, includeContent);
    } catch (err) {
      log.warn(`Failed to index container ${containerPath}:`, err);
      if (current === binding) setIndexing(false);
    }
  };

  /**
   * Index all currently discovered containers.
   */
  const indexAllDiscovered = async (includeContent = false) => {
    if (!searchAvailable()) return;
    if (!indexReady()) return;
    const paths = deps.discoveredFilePaths();
    if (paths.length === 0) return;
    const current = binding;
    try {
      setIndexError("");
      setIndexProgress(null);
      setIndexing(true);
      await indexAllContainers(paths, includeContent);
      if (includeContent && current === binding && indexing()) await refreshStats();
    } catch (err) {
      log.warn("Failed to index all containers:", err);
      if (current === binding) setIndexError(String(err).startsWith("Partial index.")
        ? String(err) : "Indexing failed. Check evidence access and retry.");
    } finally {
      if (current === binding) setIndexing(false);
    }
  };

  /**
   * Rebuild the entire search index from scratch.
   */
  const rebuildIndex = async (includeContent = false) => {
    if (!searchAvailable()) return;
    if (!indexReady()) return;
    const paths = deps.discoveredFilePaths();
    const current = binding;
    try {
      setIndexing(true);
      await rebuildSearchIndex(paths, includeContent);
    } catch (err) {
      log.warn("Failed to rebuild search index:", err);
      if (current === binding) setIndexing(false);
    }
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
      // ignore
    }
  };

  return {
    /** Whether the search index is open and ready for queries */
    indexReady,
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
