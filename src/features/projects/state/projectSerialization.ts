// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/** Prepare the .cffx snapshot using the existing project and the current UI state. */
import { recordedComparison } from "@/types/hash";
import { getBasename } from "@/utils/pathUtils";
import type {
  FFXProject,
  ProjectTab,
  ProjectHashHistory,
  ProcessedDatabaseState,
  ProjectUIState,
  FilterState,
  EvidenceCache,
  CachedDiscoveredFile,
  CachedContainerInfo,
  CachedFileHash,
  CaseDocumentsCache,
} from "@/types/project";
import {
  PROJECT_FILE_VERSION,
  generateId,
  nowISO,
  createDefaultUIState,
  createDefaultFilterState,
  createDefaultSettings,
} from "@/types/project";
import { getAppVersion } from "./useProjectState";
import type { BuildProjectOptions, ProjectStateSignals } from "./types";

export function uniqueProjectFilePaths(tabs: ProjectTab[]): string[] {
  return Array.from(new Set(tabs.map(tab => tab.file_path).filter(Boolean)));
}

export async function buildProjectFromState(
  signals: ProjectStateSignals,
  options: BuildProjectOptions,
): Promise<FFXProject> {
  const {
    rootPath,
    projectName,
    centerTabs = [],
    activeTabId = null,
    viewMode = "info",
    openTabs = [], // legacy fallback
    activeTabPath = null, // legacy fallback
    hashHistory,
    processedDatabases = [],
    selectedProcessedDb = null,
    uiState = {},
    filterState: inputFilterState,
    evidenceCache: inputEvidenceCache,
    processedDbCache: inputProcessedDbCache,
    caseDocumentsCache: inputCaseDocsCache,
  } = options;

  const existingProject = signals.project();
  const now = nowISO();
  const username = signals.currentUser();
  const appVersion = await getAppVersion();
  const name = projectName || existingProject?.name || getBasename(rootPath) || 'Untitled';

  // Convert center tabs to project format (new system)
  let tabs: ProjectTab[];
  let computedActiveTabPath: string | null = activeTabPath;

  if (centerTabs.length > 0) {
    // Use new center tabs system
    tabs = centerTabs.map((tab, index) => {
      const projectTab: ProjectTab & Record<string, unknown> = {
        id: tab.id,
        type: tab.type,
        file_path: tab.file?.path || tab.documentPath || tab.entry?.containerPath || tab.processedDb?.path || "",
        name: tab.title,
        subtitle: tab.subtitle,
        order: index,
        container_type: tab.file?.container_type,
        document_path: tab.documentPath,
        entry_path: tab.entry?.entryPath,
        entry_container_path: tab.entry?.containerPath,
        entry_name: tab.entry?.name,
        processed_db_path: tab.processedDb?.path,
        processed_db_type: tab.processedDb?.db_type,
        collection_id: tab.collectionId,
        collection_read_only: tab.collectionReadOnly,
        collection_list_view: tab.collectionListView,
        last_viewed: now,
      };

      if (tab.entry) {
        projectTab.entry_size = tab.entry.size;
        projectTab.entry_is_dir = tab.entry.isDir;
        projectTab.entry_is_vfs_entry = tab.entry.isVfsEntry;
        projectTab.entry_is_archive_entry = tab.entry.isArchiveEntry;
        projectTab.entry_is_disk_file = tab.entry.isDiskFile;
        projectTab.entry_container_type = tab.entry.containerType;
        projectTab.entry_metadata = tab.entry.metadata;
        projectTab.entry_data_addr = tab.entry.dataAddr;
        projectTab.entry_item_addr = tab.entry.itemAddr;
        projectTab.entry_compressed_size = tab.entry.compressedSize;
        projectTab.entry_data_end_addr = tab.entry.dataEndAddr;
        projectTab.entry_metadata_addr = tab.entry.metadataAddr;
        projectTab.entry_first_child_addr = tab.entry.firstChildAddr;
      }

      return projectTab;
    });

    // Find active tab path for backwards compatibility
    if (activeTabId) {
      const activeTab = centerTabs.find(t => t.id === activeTabId);
      if (activeTab) {
        computedActiveTabPath = activeTab.file?.path || activeTab.documentPath || activeTab.entry?.containerPath || activeTab.processedDb?.path || null;
      }
    }
  } else if (openTabs.length > 0) {
    // Fallback to legacy tab format
    tabs = openTabs.map((tab, index) => ({
      id: `evidence:${tab.file.path}`,
      type: "evidence" as const,
      file_path: tab.file.path,
      name: tab.file.filename,
      order: index,
      container_type: tab.file.container_type,
      last_viewed: now,
    }));
    computedActiveTabPath = activeTabPath;
  } else {
    tabs = [];
  }

  // Convert hash history to project format
  const hashHistoryObj: ProjectHashHistory = { files: {} };
  hashHistory.forEach((entries, filePath) => {
    // Filter out entries with missing/invalid hash values
    const validEntries = entries.filter(entry =>
      entry.hash && typeof entry.hash === 'string' && entry.hash.trim().length > 0
    );

    if (validEntries.length === 0) return; // Skip files with no valid hashes

    hashHistoryObj.files[filePath] = validEntries.map(entry => {
      const missingReferenceTime = entry.source === "stored" && entry.timestamp?.getTime() === 0;
      const at = entry.recorded?.computed_at ??
        (!missingReferenceTime && entry.timestamp instanceof Date && Number.isFinite(entry.timestamp.getTime())
          ? entry.timestamp.toISOString() : "");
      // Highlighting the stored reference does not mean a comparison took
      // place at the time the evidence was originally acquired.
      const comparison = entry.source !== "stored" && entry.comparison_source !== "history" &&
        typeof entry.verified === "boolean" && entry.verified_against
        ? recordedComparison(entry.algorithm, entry.hash, {
            result: entry.verified ? "match" : "mismatch",
            verified_against: entry.verified_against,
            verified_at: at,
          })
        : undefined;
      const verification = entry.recorded?.verification ?? comparison;
      const source = entry.source === "verified" && verification?.result !== "match"
        ? verification ? "computed" : "unknown"
        : entry.source;
      return {
        algorithm: entry.algorithm || "UNKNOWN",
        hash_value: entry.hash,
        computed_at: at,
        timestamp_recorded: entry.recorded?.timestamp_recorded ?? (source === "stored" ? !!at : undefined),
        source: source === "unknown" ? undefined : source,
        comparison_source: source === "stored" ? undefined : entry.comparison_source,
        verification,
      };
    });
  });

  // Build processed database state with full caching
  const processedDbState: ProcessedDatabaseState = {
    loaded_paths: processedDatabases.map(db => db.path),
    selected_path: selectedProcessedDb?.path || null,
    detail_view_type: inputProcessedDbCache?.detailViewType || null,
    integrity: existingProject?.processed_databases?.integrity || {},
    cached_metadata: Object.fromEntries(
      processedDatabases.map(db => [db.path, {
        db_type: db.db_type,
        name: db.name,
        case_name: db.case_name,
        case_number: db.case_number,
        examiner: db.examiner,
      }])
    ),
    // Include full database objects for complete restoration
    cached_databases: inputProcessedDbCache?.databases || processedDatabases,
    // Include AXIOM-specific cached data
    cached_axiom_case_info: inputProcessedDbCache?.axiomCaseInfo,
    cached_artifact_categories: inputProcessedDbCache?.artifactCategories,
  };

  // Build case documents cache (if provided)
  let caseDocumentsCache: CaseDocumentsCache | undefined;
  if (inputCaseDocsCache && inputCaseDocsCache.documents.length > 0) {
    caseDocumentsCache = {
      documents: inputCaseDocsCache.documents.map(doc => ({
        path: doc.path,
        filename: doc.filename,
        document_type: doc.document_type,
        size: doc.size,
        format: doc.format,
        case_number: doc.case_number,
        evidence_id: doc.evidence_id,
        modified: doc.modified,
      })),
      search_path: inputCaseDocsCache.searchPath,
      cached_at: now,
      valid: true,
    };
  }

  // Build evidence cache from current state (if provided)
  let evidenceCache: EvidenceCache | undefined;
  if (inputEvidenceCache) {
    const { discoveredFiles, fileInfoMap, fileHashMap } = inputEvidenceCache;

    // Convert discovered files to cacheable format
    const cachedFiles: CachedDiscoveredFile[] = discoveredFiles.map(f => ({
      path: f.path,
      filename: f.filename,
      container_type: f.container_type,
      size: f.size,
      segment_count: f.segment_count ?? 1,
      created: f.created,
      modified: f.modified,
    }));

    // Convert file info map to cacheable format (serialize unknown types)
    const cachedFileInfo: Record<string, CachedContainerInfo> = {};
    fileInfoMap.forEach((info, path) => {
      cachedFileInfo[path] = {
        container: info.container,
        ad1: info.ad1 ?? undefined,
        e01: info.e01 ?? undefined,
        l01: info.l01 ?? undefined,
        raw: info.raw ?? undefined,
        archive: info.archive ?? undefined,
        ufed: info.ufed ?? undefined,
        note: info.note ?? undefined,
        companion_log: info.companion_log ?? undefined,
      };
    });

    // Convert file hash map to cacheable format
    const cachedHashes: Record<string, CachedFileHash> = {};
    fileHashMap.forEach((hashInfo, path) => {
      const repeat = hashInfo.comparisonSource === "history";
      const comparison = !repeat && typeof hashInfo.verified === "boolean" && hashInfo.verifiedAgainst &&
        recordedComparison(hashInfo.algorithm, hashInfo.hash, {
          result: hashInfo.verified ? "match" : "mismatch",
          verified_against: hashInfo.verifiedAgainst,
          verified_at: hashInfo.computedAt ?? "",
        });
      cachedHashes[path] = {
        algorithm: hashInfo.algorithm,
        hash: hashInfo.hash,
        verified: comparison ? hashInfo.verified : undefined,
        computed_at: hashInfo.computedAt ?? "",
        verified_against: comparison || repeat ? hashInfo.verifiedAgainst : undefined,
        comparison_source: comparison || repeat ? hashInfo.comparisonSource : undefined,
      };
    });

    evidenceCache = {
      discovered_files: cachedFiles,
      file_info: cachedFileInfo,
      computed_hashes: cachedHashes,
      cached_at: now,
      valid: true,
    };
  }

  // Merge UI state
  const mergedUIState: ProjectUIState = {
    ...createDefaultUIState(),
    ...(existingProject?.ui_state || {}),
    ...uiState,
  };

  // Use existing filter state or provided, or create default
  const filterState: FilterState = inputFilterState || existingProject?.filter_state || createDefaultFilterState();

  // Build the project
  const proj: FFXProject = {
    // Metadata
    version: PROJECT_FILE_VERSION,
    project_id: existingProject?.project_id || generateId(),
    name: existingProject?.name || name,
    description: existingProject?.description,
    root_path: existingProject?.locations?.project_root || rootPath,
    created_at: existingProject?.created_at || now,
    saved_at: now,
    created_by_version: existingProject?.created_by_version || appVersion,
    saved_by_version: appVersion,

    // Users & Sessions
    users: existingProject?.users || [{
      username,
      first_access: now,
      last_access: now,
    }],
    current_user: username,
    sessions: existingProject?.sessions || [],
    current_session_id: signals.currentSessionId() || undefined,
    activity_log: existingProject?.activity_log || [],
    activity_log_limit: existingProject?.activity_log_limit ?? 1000,

    // Evidence State
    open_directories: existingProject?.open_directories || [{
      path: rootPath,
      opened_at: now,
      recursive: true,
      file_count: tabs.length,
      total_size: 0,
      last_scanned: now,
    }],
    recent_directories: existingProject?.recent_directories || [],
    tabs,
    active_tab_path: computedActiveTabPath,
    // Store center pane state for proper restoration
    center_pane_state: centerTabs.length > 0 ? {
      active_tab_id: activeTabId,
      view_mode: viewMode,
    } : undefined,
    file_selection: {
      selected_paths: options.selectedEvidencePaths ?? uniqueProjectFilePaths(tabs),
      active_path: computedActiveTabPath,
      timestamp: now,
    },
    hash_history: hashHistoryObj,
    evidence_cache: evidenceCache,

    // Processed Databases
    processed_databases: processedDbState,

    // Case Documents
    case_documents_cache: caseDocumentsCache,

    // Bookmarks & Notes
    bookmarks: existingProject?.bookmarks || [],
    notes: existingProject?.notes || [],
    tags: existingProject?.tags || [],

    // Reports
    reports: existingProject?.reports || [],

    // Searches
    saved_searches: existingProject?.saved_searches || [],
    recent_searches: existingProject?.recent_searches || [],
    filter_state: filterState,

    // UI State
    ui_state: mergedUIState,

    // Settings
    settings: existingProject?.settings || createDefaultSettings(),

    // Custom data
    custom_data: { ...existingProject?.custom_data, annotation_generation: generateId() },

    // Preserve fields that are set during creation or load but not rebuilt here
    owner_name: existingProject?.owner_name,
    case_number: existingProject?.case_number,
    case_name: existingProject?.case_name,
    locations: existingProject?.locations && evidenceCache
      ? { ...existingProject.locations, evidence_file_count: evidenceCache.discovered_files.length }
      : existingProject?.locations,
    db_path: existingProject?.db_path,
    preview_cache: existingProject?.preview_cache,
    merge_sources: existingProject?.merge_sources,
  };

  return proj;
}
