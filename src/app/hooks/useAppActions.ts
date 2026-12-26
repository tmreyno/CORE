// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * useAppActions - Provides action handlers and menu builders for the App.
 * 
 * Consolidates:
 * - Search handlers (handleSearch, handleSearchResultSelect)
 * - Context menu item builders (getFileContextMenuItems, getSaveContextMenuItems)
 */

import type { ExaminationFocus } from "@/features/examination/components/navigation";
import { getContainerBrowserMode } from "@/features/evidence/components/EvidenceTree/containerDetection";
import { untrack, type Accessor, type Setter } from "solid-js";
import type { EvidencePageRequest } from "@/features/search/types";
import type { ContextMenuItem, SearchFilter, SearchResult, TabViewMode } from "@/components";
import type { DiscoveredFile } from "@/types";
import type { useFileManager, useHashManager, useProject, BuildProjectOptions } from "@/hooks/index";
import { searchQuery, type TantivySearchOptions } from "@/features/search/api/search";
import { commands } from "@/api/commands";
import { announce } from "@/utils/accessibility";
import { logger } from "@/utils/logger";
import { getBasename } from "@/utils/pathUtils";
import { isTauri } from "@/utils/platform";
const log = logger.scope("AppActions");

const FTS_SOURCE_LABELS: Record<string, string> = {
  activity: "Activity",
  annotations: "Annotation",
  artifacts: "Artifact",
  bookmarks: "Bookmark",
  notes: "Note",
  source_analysis: "Source Analysis",
};

function canonicalFtsSource(source: string): string {
  return source === "activity_log" ? "activity" : source;
}

function ftsSourceLabel(source: string): string {
  return FTS_SOURCE_LABELS[source] ?? source.replace(/_/g, " ");
}

// =============================================================================
// Types
// =============================================================================

export interface AppActionsDeps {
  fileManager: ReturnType<typeof useFileManager>;
  hashManager: ReturnType<typeof useHashManager>;
  projectManager: ReturnType<typeof useProject>;
  toast: {
    success: (title: string, message?: string) => void;
    error: (title: string, message?: string) => void;
    info: (title: string, message?: string) => void;
  };
  setShowReportWizard: Setter<boolean>;
  setCurrentViewMode: Setter<TabViewMode>;
  setLeftCollapsed: Setter<boolean>;
  setRightCollapsed: Setter<boolean>;
  setShowSettingsPanel: Setter<boolean>;
  setShowShortcutsModal: Setter<boolean>;
  setShowPerformancePanel: Setter<boolean>;
  setShowProjectWizard: Setter<boolean>;
  setShowSearchPanel: Setter<boolean>;
  buildSaveOptions: () => BuildProjectOptions | null;
}

// =============================================================================
// Search Handlers
// =============================================================================

type EvidenceOpenDeps = {
  onOpenEntry?: (entry: import("@/features/evidence/components/EvidenceTree/types").SelectedEntry, focus?: ExaminationFocus) => void;
  onOpenEvidenceFile?: (file: DiscoveredFile) => void;
};

function openEvidenceAfterSelection(
  selectAndViewFile: (file: DiscoveredFile) => Promise<boolean | void>,
  file: DiscoveredFile,
  onOpenEvidenceFile?: (file: DiscoveredFile) => void,
) {
  void selectAndViewFile(file)
    .then(selected => {
      if (selected !== false) {
        onOpenEvidenceFile?.(file);
      }
    })
    .catch(err => {
      log.warn(`Failed to select ${file.filename || file.path}:`, err);
    });
}

export function searchEntry(result: SearchResult, containerFile: DiscoveredFile) {
  const mode = getContainerBrowserMode(containerFile.container_type);
  // Addressed AD1 hits can share a path. Older indexes and other
  // containers still use path-based selection.
  const match = mode === "ad1" && /^ad1-item:(\d+):(\d+):(\d+):/.exec(result.id);
  const addresses = match && result.id.slice(match[0].length) === containerFile.path
    ? match.slice(1).map(Number) : [];
  const [itemAddr, dataAddr, metadataAddr] = addresses;
  return {
    ...(itemAddr && addresses.every(Number.isSafeInteger)
      ? { itemAddr, dataAddr: dataAddr || null, metadataAddr: metadataAddr || null }
      : {}),
    ...(result.pageNumber && mode === "ad1" ? result.pageAddress : {}),
    containerPath: containerFile.path, entryPath: result.path,
    name: result.name, size: result.size, isDir: false,
    containerType: containerFile.container_type,
    isVfsEntry: mode === "vfs", isArchiveEntry: mode === "archive",
  };
}

export function createSearchHandlers(deps: Pick<AppActionsDeps, 'fileManager' | 'projectManager'> & EvidenceOpenDeps) {
  const { fileManager, projectManager, onOpenEvidenceFile } = deps;
  // Native record commands resolve the window's current database separately.
  // Do not send a previous project's terms to a database bound during an await.
  const owner = () => untrack(() => {
    const id = projectManager.project()?.project_id;
    const path = projectManager.projectPath?.();
    const session = projectManager.currentSessionId?.();
    return () => projectManager.project()?.project_id === id &&
      projectManager.projectPath?.() === path && projectManager.currentSessionId?.() === session;
  });
  
  /**
   * Search handler for SearchPanel — searches Tantivy index + FTS5 cross-entity.
   *
   * Tier 1: Tantivy full-text search (filenames, paths, content inside containers)
   * Tier 2: FTS5 cross-entity search (bookmarks, notes, activity log)
   * Falls back to in-memory filename search when no index is available.
   */
  const handleSearch = async (query: string, filters: SearchFilter, warn?: (message: string) => void, page?: EvidencePageRequest): Promise<SearchResult[]> => {
    if (!query || query.length < 1) return [];
    const sameOwner = owner();
    const current = () => sameOwner() && (page?.isCurrent?.() ?? true);

    const results: SearchResult[] = [];
    let tantivySearched = false;
    const extensions = filters.fileTypes?.map(t => t.trim().replace(/^\./, "").toLowerCase()).filter(Boolean);
    const matchMode = filters.useRegex ? "regex" : filters.matchMode ??
      (filters.caseSensitive || filters.contentOnly ? "substring" : "standard");
    const stored = matchMode !== "standard" && filters.source !== "records";
    if (stored && !filters.source) warn?.("This match mode searches indexed evidence only.");
    if (!stored && query.length === 1) warn?.("Enter at least two characters to search inside evidence and project records.");

    // Tier 1: Tantivy index search
    if ((stored || (isTauri && query.length >= 2)) && filters.source !== "records") {
      try {
        const opts: TantivySearchOptions = {
          query,
          limit: 200,
          matchMode,
          contentOnly: filters.contentOnly ?? false,
          caseSensitive: filters.caseSensitive ?? false,
          cursor: page?.cursor,
          containerPath: filters.containerPath,
          searchContent: filters.searchContent ?? true,
          includeDirs: filters.includeDirs ?? false,
        };
        if (extensions?.length) opts.extensions = extensions;
        if (filters.sizeRange?.min !== undefined) opts.minSize = filters.sizeRange.min;
        if (filters.sizeRange?.max !== undefined) opts.maxSize = filters.sizeRange.max;

        const searchResults = await searchQuery(opts);
        if (!current()) return [];
        tantivySearched = true;
        page?.report({
          totalHits: searchResults.totalHits,
          count: searchResults.hits.length,
          nextCursor: searchResults.nextCursor,
          snapshot: searchResults.snapshot,
          options: { ...opts, cursor: undefined },
        });

        for (const hit of searchResults.hits) {
          results.push({
            id: hit.docId,
            path: hit.entryPath || hit.containerPath,
            name: hit.filename,
            matchContext: hit.snippet || undefined,
            size: hit.size,
            isDir: hit.isDir,
            score: Math.round(hit.score * 100),
            containerPath: hit.containerPath || undefined,
            containerType: hit.containerType || undefined,
            matchType: hit.contentMatch ? "content" : hit.artifactMatch ? "artifact"
              : hit.snippet && query === 'coverage:' + hit.coverage ? "preview" : "name",
            coverage: hit.coverage,
          });
        }
      } catch (err) {
        if (!current()) return [];
        if (page?.cursor || stored || !/no (search )?index (available|open)/i.test(String(err))) throw err;
        if (isTauri) warn?.("Evidence index unavailable. Only top-level filenames and paths were checked for evidence.");
        log.warn("Tantivy search failed (index may not be open), falling back:", err);
      }
    }

    // Fallback: in-memory filename search when Tantivy not available
    if (!tantivySearched && filters.source !== "records") {
      const lowerQuery = query.toLowerCase();
      const files = fileManager.discoveredFiles();
      for (const file of files) {
        if (filters.containerPath && filters.containerPath !== file.path) continue;
        const name = getBasename(file.path) || file.path;
        if (extensions?.length) {
          const dot = name.lastIndexOf(".");
          if (dot <= 0 || !extensions.includes(name.slice(dot + 1).toLowerCase())) continue;
        }
        if (filters.sizeRange?.min !== undefined && file.size < filters.sizeRange.min) continue;
        if (filters.sizeRange?.max !== undefined && file.size > filters.sizeRange.max) continue;
        const matchesName = name.toLowerCase().includes(lowerQuery);
        const matchesPath = file.path.toLowerCase().includes(lowerQuery);
        if (matchesName || matchesPath) {
          results.push({
            id: file.path,
            path: file.path,
            name,
            size: file.size || 0,
            isDir: false,
            score: matchesName ? 100 : 50,
            matchType: matchesName ? "name" : "path",
          });
        }
      }
    }

    // Tier 2: FTS5 cross-entity search (bookmarks, notes, activity log, annotations, artifacts, analysis facts)
    if (!stored && !page?.cursor && filters.source !== "evidence" && !filters.containerPath && isTauri && query.length >= 2 && projectManager.project()) {
      try {
        // Never present stale records from a failed refresh as current matches.
        await commands.projectDb.rebuildFts();
        if (!current()) return [];
        const ftsResults = await commands.projectDb.searchFts(query, 30);
        if (!current()) return [];

        for (const r of ftsResults) {
          const sourceKey = canonicalFtsSource(r.source);
          const cleanSnippet = r.snippet.replace(/<\/?mark>/g, "");
          results.push({
            id: `fts:${r.source}:${r.id}`,
            path: r.id,
            name: `[${ftsSourceLabel(sourceKey)}] ${cleanSnippet}`.slice(0, 120),
            matchContext: r.snippet,
            size: 0,
            isDir: false,
            score: Math.max(1, 80 + Math.round(r.rank * -10)),
            matchType: sourceKey,
          });
        }
      } catch (err) {
        if (!current()) return [];
        warn?.("Project records could not be searched.");
        log.error("FTS cross-entity search failed:", err);
      }
    }
    
    // Fallback searches do not have an index cursor for another page.
    if (results.length > 300) warn?.(`Showing the top 300 of ${results.length} matches. Narrow the search to see more.`);
    return results.sort((a, b) => b.score - a.score).slice(0, 300);
  };
  
  /**
   * Handle search result selection - navigates to file or container entry.
   */
  const handleSearchResultSelect = (result: SearchResult, focus?: ExaminationFocus) => {
    const sameOwner = owner();
    const openIfCurrent = (file: DiscoveredFile) => {
      if (sameOwner()) onOpenEvidenceFile?.(file);
    };
    // FTS cross-entity result — notify with match info
    if (result.id.startsWith("fts:")) {
      const source = result.matchType || "unknown";
      announce(`Found ${source} match: ${result.name}`);
      return;
    }

    if (result.containerPath) {
      // Result is inside a container - find container and select entry
      const containerFile = fileManager.discoveredFiles().find(f => f.path === result.containerPath);
      if (containerFile) {
        const mode = getContainerBrowserMode(containerFile.container_type);
        if (deps.onOpenEntry && !result.isDir && result.path && result.path !== containerFile.path &&
            (mode === "ad1" || mode === "vfs" || mode === "archive")) {
          const entry = searchEntry(result, containerFile);
          if (focus) deps.onOpenEntry(entry, focus);
          else deps.onOpenEntry(entry);
        } else {
          openEvidenceAfterSelection(fileManager.selectAndViewFile, containerFile, openIfCurrent);
        }
        announce(`Found ${result.name} in ${getBasename(containerFile.path)}`);
      }
    } else {
      // Result is a top-level file
      const file = fileManager.discoveredFiles().find(f => f.path === result.path);
      if (file) {
        openEvidenceAfterSelection(fileManager.selectAndViewFile, file, openIfCurrent);
        announce(`Selected ${result.name}`);
      }
    }
  };
  
  return { handleSearch, handleSearchResultSelect };
}

// =============================================================================
// Context Menu Builders
// =============================================================================

export function createContextMenuBuilders(deps: Pick<AppActionsDeps, 'fileManager' | 'hashManager' | 'projectManager' | 'toast' | 'buildSaveOptions'> & EvidenceOpenDeps) {
  const { fileManager, hashManager, projectManager, toast, buildSaveOptions, onOpenEvidenceFile } = deps;
  
  /**
   * Get context menu items for a file.
   */
  const getFileContextMenuItems = (file: Accessor<DiscoveredFile | null>): ContextMenuItem[] => {
    const f = file();
    if (!f) return [];
    
    return [
      { id: "open", label: "Open", icon: "📂", onSelect: () => {
        openEvidenceAfterSelection(fileManager.selectAndViewFile, f, onOpenEvidenceFile);
      } },
      { id: "sep1", label: "", separator: true },
      { id: "hash", label: "Compute Hash", icon: "🔐", shortcut: "cmd+h", onSelect: () => hashManager.hashSingleFile(f) },
      { id: "sep2", label: "", separator: true },
      { id: "select", label: fileManager.selectedFiles().has(f.path) ? "Deselect" : "Select", icon: fileManager.selectedFiles().has(f.path) ? "☐" : "☑", onSelect: () => fileManager.toggleFileSelection(f.path) },
      { id: "sep3", label: "", separator: true },
      { id: "copy-path", label: "Copy Path", icon: "📋", onSelect: () => {
        navigator.clipboard.writeText(f.path);
        toast.success("Path copied to clipboard");
      }},
      { id: "copy-name", label: "Copy Name", icon: "📋", onSelect: () => {
        const name = getBasename(f.path) || f.path;
        navigator.clipboard.writeText(name);
        toast.success("Name copied to clipboard");
      }},
      { id: "sep4", label: "", separator: true },
      { id: "bookmark", label: "Bookmark", icon: "📑", onSelect: () => {
        const name = getBasename(f.path) || f.path;
        projectManager.addBookmark({
          target_type: "file",
          target_path: f.path,
          name,
        });
        toast.success("Bookmark added", name);
      }},
      { id: "add-note", label: "Add Note", icon: "📝", onSelect: () => {
        const name = getBasename(f.path) || f.path;
        projectManager.addNote({
          target_type: "file",
          target_path: f.path,
          title: `Note on ${name}`,
          content: "",
        });
        toast.success("Note created", `Note added for ${name}`);
      }},
    ];
  };
  
  /**
   * Get context menu items for the save button.
   */
  const getSaveContextMenuItems = (): ContextMenuItem[] => {
    const hasEvidence = !!fileManager.scanDir();
    const hasExistingProject = !!projectManager.projectPath();
    
    return [
      { 
        id: "auto-save", 
        label: "Auto-save", 
        checked: projectManager.autoSaveEnabled(),
        onSelect: () => {
          const enabled = !projectManager.autoSaveEnabled();
          projectManager.setAutoSaveEnabled(enabled);
          if (enabled) {
            projectManager.startAutoSave();
            toast.success("Auto-save enabled", "Project will be saved automatically");
          } else {
            projectManager.stopAutoSave();
            toast.info("Auto-save disabled");
          }
        }
      },
      { id: "sep1", label: "", separator: true },
      { 
        id: "save", 
        label: "Save", 
        shortcut: "cmd+s",
        disabled: !hasEvidence || !hasExistingProject,
        onSelect: async () => {
          const options = buildSaveOptions();
          if (options && projectManager.projectPath()) {
            try {
              const result = await projectManager.saveProject(options, projectManager.projectPath()!);
              if (result.success) {
                toast.success("Project Saved", "Your project has been saved");
              } else if (result.error && result.error !== "Save cancelled") {
                toast.error("Save Failed", result.error);
              }
            } catch (err) {
              toast.error("Save Failed", "Could not save the project");
            }
          }
        }
      },
      { 
        id: "save-as", 
        label: "Save As...", 
        shortcut: "cmd+shift+s",
        disabled: !hasEvidence,
        onSelect: async () => {
          const options = buildSaveOptions();
          if (options) {
            try {
              const result = await projectManager.saveProjectAs(options);
              if (result.success) {
                toast.success("Project Saved", "New project file created");
              } else if (result.error && result.error !== "Save cancelled") {
                toast.error("Save Failed", result.error);
              }
            } catch (err) {
              toast.error("Save Failed", "Could not save the project");
            }
          }
        }
      },
    ];
  };
  
  return { getFileContextMenuItems, getSaveContextMenuItems };
}
