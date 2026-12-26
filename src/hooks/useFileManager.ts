// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal, createMemo } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { open, ask } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import type { DiscoveredFile, TreeEntry, ContainerInfo } from "../types";
import { normalizeError, formatBytes } from "../utils";
import { logAuditAction } from "../utils/telemetry";
import { logger } from "../utils/logger";
import { getPreference, getLastPath, setLastPath } from "../components/preferences";
import { dbSync } from "./project/useProjectDbSync";
import { isTauri } from "../utils/platform";

const log = logger.scope("FileManager");
const BROWSER_METADATA_MESSAGE =
  "Container metadata loading is available in the desktop app. Browser preview can use cached .cffx metadata only.";

function cachedInfoSatisfiesRequest(info: ContainerInfo, includeTree: boolean): boolean {
  if (!includeTree) return true;
  if (!info.ad1) return true;
  return Array.isArray(info.ad1.tree);
}

// System stats interface (matches Rust struct with serde rename_all = "camelCase")
export interface NetworkInterfaceInfo {
  name: string;
  macAddress: string;
  ipAddresses: string[];
}

export interface SystemStats {
  cpuUsage: number;
  memoryUsed: number;
  memoryTotal: number;
  memoryPercent: number;
  appCpuUsage: number;
  appMemory: number;
  appThreads: number;
  cpuCores: number;
  osName: string;
  osVersion: string;
  longOsVersion: string;
  hostname: string;
  cpuBrand: string;
  cpuArch: string;
  kernelVersion: string;
  uptimeSecs: number;
  bootTimeEpoch: number;
  physicalCores: number;
  cpuFrequencyMhz: number;
  cpuVendor: string;
  totalSwap: number;
  usedSwap: number;
  timezone: string;
  networkInterfaces: NetworkInterfaceInfo[];
  systemSerialNumber: string;
  systemModel: string;
  systemManufacturer: string;
}

export interface FileStatus {
  status: string;
  progress: number;
  error?: string;
  // Decompression progress (for E01/compressed containers)
  chunksProcessed?: number;
  chunksTotal?: number;
}

export function useFileManager() {
  log.debug("Hook initialized");
  
  // Directory state
  const [scanDir, setScanDir] = createSignal("");
  const [recursiveScan, setRecursiveScan] = createSignal(true);
  
  // File discovery state
  const [scanningEvidence, setScanningEvidence] = createSignal(false);
  const [discoveredFiles, setDiscoveredFiles] = createSignal<DiscoveredFile[]>([]);
  const [selectedFiles, setSelectedFiles] = createSignal<Set<string>>(new Set());
  const [activeFile, setActiveFile] = createSignal<DiscoveredFile | null>(null);
  const [hoveredFile, setHoveredFile] = createSignal<string | null>(null);
  
  // File info and status maps
  const [fileInfoMap, setFileInfoMap] = createSignal<Map<string, ContainerInfo>>(new Map());
  const [fileStatusMap, setFileStatusMap] = createSignal<Map<string, FileStatus>>(new Map());
  
  // Tree state for AD1 files
  const [tree, setTree] = createSignal<TreeEntry[]>([]);
  const [treeFilter, setTreeFilter] = createSignal("");
  
  // File type filter - null means show all
  const [typeFilter, setTypeFilter] = createSignal<string | null>(null);
  
  // Keyboard navigation - index of focused file in filtered list
  const [focusedFileIndex, setFocusedFileIndex] = createSignal<number>(-1);
  
  // Status state
  const [busy, setBusy] = createSignal(false);
  const [statusMessage, setStatusMessage] = createSignal("Ready");
  const [statusKind, setStatusKind] = createSignal<"idle" | "working" | "ok" | "error">("idle");
  
  // System stats
  const [systemStats, setSystemStats] = createSignal<SystemStats | null>(null);
  
  // Loading progress state
  const [loadProgress, setLoadProgress] = createSignal<{ show: boolean; title: string; message: string; current: number; total: number; cancelled: boolean }>({
    show: false, title: "", message: "", current: 0, total: 0, cancelled: false
  });
  
  // Setup system stats listener
  const setupSystemStatsListener = async (): Promise<() => void> => {
    if (!isTauri) {
      log.debug("Skipping system stats listener outside Tauri runtime");
      return () => {};
    }

    // Fire-and-forget initial stats fetch — don't block mount on backend response.
    // The 2-second system-stats monitor will populate stats shortly anyway.
    invoke<SystemStats>("get_system_stats")
      .then((stats) => setSystemStats(stats))
      .catch((e) => log.error("Failed to get initial system stats:", e));
    
    const unlisten = await listen<SystemStats>("system-stats", (event) => {
      setSystemStats(event.payload);
    });
    
    return unlisten;
  };

  // Computed values
  const filteredFiles = createMemo(() => {
    const filter = typeFilter();
    if (!filter) return discoveredFiles();
    return discoveredFiles().filter(f => f.container_type === filter);
  });
  
  const allFilesSelected = createMemo(() => {
    const files = filteredFiles();
    return files.length > 0 && files.every(f => selectedFiles().has(f.path));
  });
  
  const selectedCount = createMemo(() => selectedFiles().size);
  
  const filteredTree = createMemo(() => {
    const f = treeFilter().trim().toLowerCase();
    return (f ? tree().filter(e => e.path.toLowerCase().includes(f)) : tree()).slice(0, 500);
  });
  
  const totalSize = createMemo(() => discoveredFiles().reduce((s, f) => s + f.size, 0));
  
  const containerStats = createMemo(() => {
    const stats: Record<string, number> = {};
    discoveredFiles().forEach(f => stats[f.container_type] = (stats[f.container_type] || 0) + 1);
    return stats;
  });

  // Status helpers
  const setWorking = (msg: string) => {
    setBusy(true);
    setStatusKind("working");
    setStatusMessage(msg);
  };
  
  const setOk = (msg: string) => {
    setBusy(false);
    setStatusKind("ok");
    setStatusMessage(msg);
  };
  
  const setError = (msg: string) => {
    setBusy(false);
    setStatusKind("error");
    setStatusMessage(msg);
  };
  
  const updateFileStatus = (path: string, status: string, progress: number, error?: string, chunksProcessed?: number, chunksTotal?: number) => {
    _pendingStatusUpdates.delete(path);
    const m = new Map(fileStatusMap());
    m.set(path, { status, progress, error, chunksProcessed, chunksTotal });
    setFileStatusMap(m);
  };

  // Buffered/throttled variant: during large batch operations (hashing many files),
  // progress events arrive faster than the UI can render. This buffers updates into
  // a mutable map and flushes to the reactive signal at most once per animation frame,
  // preventing the "Not Responding" freeze on Windows.
  const _pendingStatusUpdates = new Map<string, FileStatus>();
  let _statusFlushScheduled = false;

  const flushFileStatusUpdates = () => {
    _statusFlushScheduled = false;
    if (_pendingStatusUpdates.size === 0) return;
    const m = new Map(fileStatusMap());
    for (const [path, entry] of _pendingStatusUpdates) {
      m.set(path, entry);
    }
    _pendingStatusUpdates.clear();
    setFileStatusMap(m);
  };

  /** Batched version — buffers updates and flushes once per animation frame. */
  const updateFileStatusThrottled = (path: string, status: string, progress: number, error?: string, chunksProcessed?: number, chunksTotal?: number) => {
    _pendingStatusUpdates.set(path, { status, progress, error, chunksProcessed, chunksTotal });
    if (!_statusFlushScheduled) {
      _statusFlushScheduled = true;
      requestAnimationFrame(flushFileStatusUpdates);
    }
  };

  // Toggle type filter
  const toggleTypeFilter = (type: string) => {
    setTypeFilter(prev => prev === type ? null : type);
    setFocusedFileIndex(-1);
  };
  
  // Keyboard navigation handler for file list
  const handleFileListKeyDown = (e: KeyboardEvent, onSelect: (file: DiscoveredFile) => void, onToggle: (path: string) => void) => {
    const files = filteredFiles();
    if (files.length === 0) return;
    
    const currentIndex = focusedFileIndex();
    let newIndex = currentIndex;
    
    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        if (currentIndex < files.length - 1) {
          newIndex = currentIndex + 1;
        } else if (currentIndex === -1 && files.length > 0) {
          newIndex = 0;
        }
        break;
      case "ArrowUp":
        e.preventDefault();
        if (currentIndex > 0) {
          newIndex = currentIndex - 1;
        }
        break;
      case "Enter":
        e.preventDefault();
        if (currentIndex >= 0 && currentIndex < files.length) {
          onSelect(files[currentIndex]);
        }
        return;
      case " ":
        e.preventDefault();
        if (currentIndex >= 0 && currentIndex < files.length) {
          onToggle(files[currentIndex].path);
        }
        return;
      case "Home":
        e.preventDefault();
        if (files.length > 0) newIndex = 0;
        break;
      case "End":
        e.preventDefault();
        if (files.length > 0) newIndex = files.length - 1;
        break;
      case "Escape":
        e.preventDefault();
        setTypeFilter(null);
        setFocusedFileIndex(-1);
        return;
      default:
        return;
    }
    
    if (newIndex !== currentIndex && newIndex >= 0) {
      setFocusedFileIndex(newIndex);
      setTimeout(() => {
        const fileList = document.querySelector('.file-list');
        const focusedRow = fileList?.querySelector(`[data-index="${newIndex}"]`);
        focusedRow?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      }, 0);
    }
  };

  // File selection
  const toggleFileSelection = (path: string) => {
    const c = new Set(selectedFiles());
    c.has(path) ? c.delete(path) : c.add(path);
    setSelectedFiles(c);
  };
  
  const toggleSelectAll = () => {
    const files = filteredFiles();
    const current = new Set(selectedFiles());
    
    if (allFilesSelected()) {
      // Deselect only the filtered files (keep other selections)
      files.forEach(f => current.delete(f.path));
    } else {
      // Add filtered files to current selection (accumulate)
      files.forEach(f => current.add(f.path));
    }
    
    setSelectedFiles(current);
  };

  // Browse for directory
  const browseScanDir = async (): Promise<void> => {
    log.debug("browseScanDir called");
    if (!isTauri) {
      setError("Directory browsing is available in the desktop app. In browser preview, open a .cffx project file instead.");
      return;
    }

    try {
      const defaultPath = getLastPath("evidence");
      log.debug(`Opening directory picker, defaultPath=${defaultPath}`);
      const selected = await open({ 
        title: "Select Evidence Directory", 
        multiple: false, 
        directory: true,
        defaultPath,
      });
      if (selected) {
        log.debug(`User selected directory: ${selected}`);
        setLastPath("evidence", selected);
        setScanDir(selected);
        await scanForFiles(selected);
      } else {
        log.debug("User cancelled directory picker");
      }
    } catch (err) {
      log.error("browseScanDir FAILED:", err);
      setError(normalizeError(err));
    }
  };

  // Scan for files
  // If skipHashLoading is true, don't auto-load hashes (they were pre-loaded elsewhere)
  const scanForFiles = async (dir?: string, preloadedInfo?: Map<string, ContainerInfo>, skipHashLoading = false, approvedPaths?: ReadonlySet<string>): Promise<void> => {
    const targetDir = dir || scanDir();
    log.debug(`scanForFiles called, dir=${targetDir}, recursive=${recursiveScan()}, skipHashLoading=${skipHashLoading}`);
    
    if (!targetDir.trim()) {
      log.debug("No directory specified");
      setError("Select a directory first");
      return;
    }

    if (!isTauri) {
      setError("Evidence directory scanning is available in the desktop app. Browser preview can restore evidence only from a .cffx cache.");
      return;
    }
    
    // Clear previous results
    if (scanningEvidence()) return;
    setScanningEvidence(true);
    log.debug("Clearing previous scan results");
    setDiscoveredFiles([]);
    setSelectedFiles(new Set<string>());
    setFileInfoMap(new Map());
    setFileStatusMap(new Map());
    setActiveFile(null);
    setTree([]);
    setWorking("Scanning for evidence files...");
    
    // Use streaming scan with batched appending for performance.
    // Instead of copying the entire array on every event (O(n²)),
    // we buffer incoming files and flush them in batches.
    const SCAN_BATCH_INTERVAL_MS = 80;
    let scanBuffer: DiscoveredFile[] = [];
    let scanFlushTimer: ReturnType<typeof setTimeout> | null = null;

    const flushScanBuffer = () => {
      if (scanBuffer.length === 0) return;
      const batch = scanBuffer;
      scanBuffer = [];
      setDiscoveredFiles(prev => [...prev, ...batch]);

      // Write-through: batch-record evidence files in .ffxdb (single IPC call + transaction)
      const now = new Date().toISOString();
      const dbFiles = batch.map(file => ({
        id: file.path,
        path: file.path,
        filename: file.filename,
        containerType: file.container_type,
        totalSize: file.size,
        segmentCount: file.segment_count ?? 1,
        discoveredAt: now,
      }));
      dbSync.batchUpsertEvidenceFiles(dbFiles);
    };

    let unlisten: (() => void) | undefined;
    try {
      unlisten = await listen<DiscoveredFile>("scan-file-found", (e) => {
        if (approvedPaths && !approvedPaths.has(e.payload.path)) return;
        scanBuffer.push(e.payload);
        if (scanFlushTimer === null) {
          scanFlushTimer = setTimeout(() => {
            scanFlushTimer = null;
            flushScanBuffer();
          }, SCAN_BATCH_INTERVAL_MS);
        }
      });

      log.debug("Invoking scan_directory_streaming");
      const found = await invoke<number>("scan_directory_streaming", { dirPath: targetDir, recursive: !!approvedPaths || recursiveScan() });
      // Short scans can finish before the first scheduled batch.
      flushScanBuffer();
      const count = approvedPaths ? discoveredFiles().length : found;
      log.debug(`Scan complete, found ${count} files`);
      setOk(`Found ${count} evidence file(s) • ${formatBytes(discoveredFiles().reduce((s, f) => s + f.size, 0))}`);
      
      // If pre-loaded info was provided, use it
      if (preloadedInfo && preloadedInfo.size > 0) {
        setFileInfoMap(preloadedInfo);
        setOk(`Found ${count} file(s) • Stored hashes loaded`);
      } else if (!skipHashLoading) {
        // Auto-load only stored hashes (fast info) after scan
        loadStoredHashesInBackground();
      } else {
        setOk(`Found ${count} evidence file${count === 1 ? "" : "s"}`);
      }
    } catch (err) {
      setError(normalizeError(err));
    } finally {
      // Flush any remaining buffered scan results
      if (scanFlushTimer !== null) {
        clearTimeout(scanFlushTimer);
        scanFlushTimer = null;
      }
      flushScanBuffer();
      setScanningEvidence(false);
      unlisten?.();
    }
  };
  
  // Load only stored hashes in background (fast - no heavy parsing)
  // Uses batched parallelism (5 concurrent IPC calls) for faster loading
  const loadStoredHashesInBackground = async (): Promise<void> => {
    const files = discoveredFiles();
    if (files.length === 0) return;
    if (!isTauri) {
      setOk(`Restored ${files.length} file(s) from project cache`);
      return;
    }
    
    let loaded = 0;
    const total = files.length;
    const accumulated = new Map(fileInfoMap());
    const BATCH_SIZE = 5;
    
    setLoadProgress({ show: true, title: "Loading Stored Hashes", message: "Reading container headers...", current: 0, total, cancelled: false });
    
    // Filter to only files that need loading
    const filesToLoad = files.filter(f => !accumulated.has(f.path));
    const alreadyCached = files.length - filesToLoad.length;
    loaded = alreadyCached;
    
    if (alreadyCached > 0) {
      setLoadProgress(prev => ({ ...prev, current: loaded }));
    }
    
    // Process in batches of BATCH_SIZE
    for (let i = 0; i < filesToLoad.length; i += BATCH_SIZE) {
      // Check for cancellation before each batch
      if (loadProgress().cancelled) {
        setFileInfoMap(accumulated);
        setLoadProgress(prev => ({ ...prev, show: false }));
        setOk(`Cancelled • Loaded ${loaded}/${total} files`);
        return;
      }
      
      const batch = filesToLoad.slice(i, i + BATCH_SIZE);
      const results = await Promise.allSettled(
        batch.map(file => 
          invoke<ContainerInfo>("logical_info_fast", { inputPath: file.path })
            .then(result => ({ file, result, ok: true as const }))
            .catch(err => {
              log.warn(`Failed to load info for ${file.filename}:`, err);
              return { file, result: null, ok: false as const };
            })
        )
      );
      
      for (const settled of results) {
        if (settled.status === "fulfilled" && settled.value.ok) {
          accumulated.set(settled.value.file.path, settled.value.result!);
        }
        loaded++;
      }
      
      const lastFile = batch[batch.length - 1];
      setLoadProgress(prev => ({ ...prev, current: loaded, message: `${lastFile.filename}` }));
    }
    
    setFileInfoMap(accumulated);
    setLoadProgress(prev => ({ ...prev, show: false }));
    setOk(`Found ${total} file(s) • Stored hashes loaded`);
  };
  
  // Cancel loading
  const cancelLoading = () => {
    setLoadProgress(prev => ({ ...prev, cancelled: true }));
  };

  // Load file info for a single file
  const loadFileInfo = async (file: DiscoveredFile, includeTree = false): Promise<ContainerInfo> => {
    const cached = fileInfoMap().get(file.path);
    if (cached && cachedInfoSatisfiesRequest(cached, includeTree)) {
      return cached;
    }
    if (!isTauri) {
      updateFileStatus(file.path, "metadata-unavailable", 0, BROWSER_METADATA_MESSAGE);
      throw new Error(BROWSER_METADATA_MESSAGE);
    }

    updateFileStatus(file.path, "reading-metadata", 0);
    try {
      const result = await invoke<ContainerInfo>("logical_info", { inputPath: file.path, includeTree });
      setFileInfoMap(prev => {
        const m = new Map(prev);
        m.set(file.path, result);
        return m;
      });
      updateFileStatus(file.path, "loaded", 100);
      if (includeTree && result.ad1?.tree) {
        setTree(result.ad1.tree);
        setActiveFile(file);
      }
      return result;
    } catch (err) {
      updateFileStatus(file.path, "error", 0, normalizeError(err));
      throw err;
    }
  };

  // Load all file info (full details with progress modal)
  // Uses batched parallelism (3 concurrent IPC calls — lower than fast-info since these are heavier)
  const loadAllInfo = async (): Promise<void> => {
    const files = discoveredFiles();
    if (files.length === 0) return;
    if (!isTauri) {
      setOk(`Restored ${files.length} file(s) from project cache`);
      return;
    }
    
    const total = files.length;
    let loaded = 0;
    const accumulated = new Map(fileInfoMap());
    const BATCH_SIZE = 3;
    
    setLoadProgress({ show: true, title: "Loading Full Details", message: "Parsing container metadata...", current: 0, total, cancelled: false });
    
    // Filter to only files that need loading
    const filesToLoad = files.filter(f => !accumulated.has(f.path));
    const alreadyCached = files.length - filesToLoad.length;
    loaded = alreadyCached;
    
    if (alreadyCached > 0) {
      setLoadProgress(prev => ({ ...prev, current: loaded }));
    }
    
    // Process in batches
    for (let i = 0; i < filesToLoad.length; i += BATCH_SIZE) {
      if (loadProgress().cancelled) {
        setFileInfoMap(accumulated);
        setLoadProgress(prev => ({ ...prev, show: false }));
        setOk(`Cancelled • Loaded ${loaded}/${total} files`);
        return;
      }
      
      const batch = filesToLoad.slice(i, i + BATCH_SIZE);
      setLoadProgress(prev => ({ ...prev, current: loaded, message: `${batch[0].filename}` }));
      
      const results = await Promise.allSettled(
        batch.map(file =>
          invoke<ContainerInfo>("logical_info", { inputPath: file.path, includeTree: false })
            .then(result => ({ file, result, ok: true as const }))
            .catch(err => {
              log.warn(`Failed to load info for ${file.filename}:`, err);
              return { file, result: null, ok: false as const };
            })
        )
      );
      
      for (const settled of results) {
        if (settled.status === "fulfilled" && settled.value.ok) {
          accumulated.set(settled.value.file.path, settled.value.result!);
        }
        loaded++;
      }
    }
    
    setFileInfoMap(accumulated);
    setLoadProgress(prev => ({ ...prev, show: false }));
    setOk(`Loaded full details for ${loaded} files`);
  };

  // Select and view file
  // NOTE: We intentionally do NOT load the full tree here (includeTree: false)
  // because it can take 15-20 seconds for large AD1 files.
  // The EvidenceTree component uses V2 lazy loading APIs which are ~17,000x faster
  // (1ms for root children vs 17s for full tree parsing).
  const selectAndViewFile = async (file: DiscoveredFile): Promise<boolean> => {
    // Check for large container warning preference
    if (getPreference("warnOnLargeContainers")) {
      const thresholdGb = getPreference("largeContainerThresholdGb");
      const thresholdBytes = thresholdGb * 1024 * 1024 * 1024;
      
      if (file.size > thresholdBytes) {
        if (!isTauri) {
          log.info(
            `Skipping native large-container confirmation outside Tauri runtime for ${file.filename}`,
          );
        } else {
          const confirmed = await ask(
            `This container (${formatBytes(file.size)}) exceeds ${thresholdGb}GB.\n\nLarge containers may take longer to process and use more memory. Continue?`,
            { title: "Large Container", kind: "warning" },
          ).catch(err => {
            log.warn(`Large-container confirmation failed for ${file.filename}:`, normalizeError(err));
            return false;
          });
          if (!confirmed) return false;
        }
      }
    }
    
    setActiveFile(file);
    
    // Audit log file opened
    logAuditAction("file_opened", {
      path: file.path,
      filename: file.filename,
      containerType: file.container_type,
      size: file.size,
    });
    
    const existingInfo = fileInfoMap().get(file.path);
    
    // Load basic container info (without tree) if not already cached
    if (!existingInfo && isTauri) {
      void loadFileInfo(file, false).catch(err => {
        // Log but don't propagate - file may have missing segments
        log.warn(`Failed to load info for ${file.filename}:`, normalizeError(err));
      });
    } else if (!existingInfo) {
      updateFileStatus(file.path, "metadata-unavailable", 0, BROWSER_METADATA_MESSAGE);
    }
    // Tree is populated by EvidenceTree via V2 lazy loading APIs
    return true;
  };

  // ===== PROJECT RESTORE FUNCTIONS =====

  /**
   * Restore discovered files from project cache.
   * Called when loading a project to avoid re-scanning directories.
   */
  const restoreDiscoveredFiles = (files: DiscoveredFile[]) => {
    if (!files || files.length === 0) return;
    setDiscoveredFiles(files);

    // Ensure all restored files exist in .ffxdb (idempotent upsert).
    // The seed in useProjectDbRead only runs when totalEvidenceFiles === 0,
    // so files restored from cache may be missing from .ffxdb if the DB
    // already had some evidence files from a previous partial session.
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
        created: file.created,
        modified: file.modified,
      });
    }

    setOk(`Restored ${files.length} discovered files from project cache`);
    log.info("Restored discovered files:", files.length);
  };

  /**
   * Restore file info map from project cache.
   * Called when loading a project to avoid re-loading container info.
   */
  const restoreFileInfoMap = (infoMap: Record<string, ContainerInfo>) => {
    if (!infoMap || Object.keys(infoMap).length === 0) return;
    const map = new Map<string, ContainerInfo>();
    for (const [path, info] of Object.entries(infoMap)) {
      map.set(path, info);
    }
    setFileInfoMap(map);
    log.info("Restored file info cache:", map.size, "entries");
  };

  /**
   * Clear all file manager state (for new project or reset)
   */
  const clearAll = () => {
    // A scheduled animation frame must not put the previous case back on
    // the dashboard or attach its progress to an image in the next case.
    _pendingStatusUpdates.clear();
    setBusy(false);
    setHoveredFile(null);
    setDiscoveredFiles([]);
    setSelectedFiles(new Set<string>());
    setActiveFile(null);
    setFileInfoMap(new Map());
    setFileStatusMap(new Map());
    setTree([]);
    setTreeFilter("");
    setTypeFilter(null);
    setFocusedFileIndex(-1);
    setScanDir("");
    setStatusMessage("Ready");
    setStatusKind("idle");
    log.info("Cleared all state");
  };

  return {
    // State
    scanDir,
    setScanDir,
    recursiveScan,
    scanningEvidence,
    setRecursiveScan,
    discoveredFiles,
    selectedFiles,
    setSelectedFiles,
    activeFile,
    setActiveFile,
    hoveredFile,
    setHoveredFile,
    fileInfoMap,
    setFileInfoMap,
    fileStatusMap,
    tree,
    treeFilter,
    setTreeFilter,
    typeFilter,
    setTypeFilter,
    focusedFileIndex,
    setFocusedFileIndex,
    busy,
    statusMessage,
    statusKind,
    systemStats,
    loadProgress,
    
    // Computed
    filteredFiles,
    allFilesSelected,
    selectedCount,
    filteredTree,
    totalSize,
    containerStats,
    
    // Actions
    setWorking,
    setOk,
    setError,
    updateFileStatus,
    updateFileStatusThrottled,
    toggleTypeFilter,
    handleFileListKeyDown,
    toggleFileSelection,
    toggleSelectAll,
    browseScanDir,
    scanForFiles,
    loadFileInfo,
    loadAllInfo,
    loadStoredHashesInBackground,
    selectAndViewFile,
    setupSystemStatsListener,
    cancelLoading,
    /** Add a discovered file (e.g., for nested containers) */
    addEvidenceBatch: (files: DiscoveredFile[]) => {
      const known = new Set(discoveredFiles().map(file => file.path));
      const additions = files.filter(file => {
        if (known.has(file.path)) return false;
        known.add(file.path);
        return true;
      });
      if (!additions.length) return;
      setDiscoveredFiles(previous => [...previous, ...additions]);
      const discoveredAt = new Date().toISOString();
      dbSync.batchUpsertEvidenceFiles(additions.map(file => ({
        id: file.path, path: file.path, filename: file.filename, containerType: file.container_type,
        totalSize: file.size, segmentCount: file.segment_count ?? 1, discoveredAt,
      })));
    },
    addDiscoveredFile: (file: DiscoveredFile) => {
      // Check if file already exists
      const exists = discoveredFiles().some(f => f.path === file.path);
      if (!exists) {
        setDiscoveredFiles(prev => [...prev, file]);

        // Write-through: record evidence file in .ffxdb
        dbSync.upsertEvidenceFile({
          id: file.path,
          path: file.path,
          filename: file.filename,
          containerType: file.container_type,
          totalSize: file.size,
          segmentCount: file.segment_count ?? 1,
          discoveredAt: new Date().toISOString(),
        });
      }
    },
    // Project restore functions
    restoreDiscoveredFiles,
    restoreFileInfoMap,
    clearAll,
  };
}

export type FileManager = ReturnType<typeof useFileManager>;
