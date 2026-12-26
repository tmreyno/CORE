// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * useCenterPaneTabs - Manages unified center pane tab state
 * 
 * Consolidates tab management for all content types:
 * - Evidence files
 * - Case documents
 * - Container entries
 * - Export panel
 * - Processed databases
 */

import { createSignal, createMemo, batch, type Accessor, type Setter } from "solid-js";
import type { CenterTab, CenterTabType, CenterPaneViewMode } from "../components/layout/CenterPane";
import type { DiscoveredFile, CaseDocument, ProcessedDatabase } from "@/types";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree";
import { createDocumentEntry } from "@/features/projects/state/projectHelpers";
import * as native from "@/features/workspace/api/native";
import { isTauri } from "@/utils/platform";
import { getBasename } from "@/utils/pathUtils";
import { logger } from "@/utils/logger";

const log = logger.scope("CenterPaneTabs");

// =============================================================================
// Types
// =============================================================================

export interface CenterPaneTabsState {
  // Tab state
  tabs: Accessor<CenterTab[]>;
  setTabs: Setter<CenterTab[]>;
  activeTabId: Accessor<string | null>;
  setActiveTabId: Setter<string | null>;
  
  // View mode
  viewMode: Accessor<CenterPaneViewMode>;
  setViewMode: Setter<CenterPaneViewMode>;
  
  // Active tab helpers
  activeTab: Accessor<CenterTab | null>;
  activeTabType: Accessor<CenterTabType | null>;
  
  // Tab operations
  openEvidenceFile: (file: DiscoveredFile) => void;
  openCaseDocument: (doc: CaseDocument) => void;
  openContainerEntry: (entry: SelectedEntry) => void;
  openProcessedDatabase: (db: ProcessedDatabase) => void;
  openExportTab: () => void;
  openEvidenceCollection: (collectionId?: string, readOnly?: boolean) => void;
  openEvidenceCollectionList: () => void;
  openHelpTab: () => void;
  closeTab: (tabId: string) => void;
  closeAllTabs: () => void;
  
  // Recently closed tracking (prevents immediate re-open)
  recentlyClosed: Accessor<Set<string>>;
  clearRecentlyClosed: () => void;
}

// =============================================================================
// Hook
// =============================================================================

export function useCenterPaneTabs(): CenterPaneTabsState {
  log.debug("Initializing center pane tab system");

  // Core state
  const [tabs, setTabs] = createSignal<CenterTab[]>([]);
  const [activeTabId, setActiveTabId] = createSignal<string | null>(null);
  const [viewMode, setViewMode] = createSignal<CenterPaneViewMode>("info");
  const [recentlyClosed, setRecentlyClosed] = createSignal<Set<string>>(new Set());

  // Derived state
  const activeTab = createMemo(() => {
    const id = activeTabId();
    if (!id) return null;
    return tabs().find(t => t.id === id) ?? null;
  });

  const activeTabType = createMemo(() => activeTab()?.type ?? null);

  // Helper to generate tab ID
  const generateTabId = (type: CenterTabType, path: string) => `${type}:${path}`;
  const generateEntryTabId = (entry: SelectedEntry) =>
    generateTabId("entry", `${entry.containerPath}::${entry.entryPath}${entry.itemAddr ? `#item=${entry.itemAddr}` : ""}`);
  const viewModeForTab = (tab: CenterTab): CenterPaneViewMode => {
    switch (tab.type) {
      case "entry":
      case "document":
        return "document";
      case "export":
        return "export";
      default:
        return "info";
    }
  };

  // Open an evidence file as a tab
  const openEvidenceFile = (file: DiscoveredFile) => {
    const tabId = generateTabId("evidence", file.path);
    
    // Clear recently closed when opening any item
    if (recentlyClosed().size > 0) {
      setRecentlyClosed(new Set<string>());
    }
    
    // Check if tab already exists. Older project saves could restore an
    // evidence tab with a stale ID, so match by resolved evidence path too.
    const existing = tabs().find(
      t => t.id === tabId || (t.type === "evidence" && t.file?.path === file.path),
    );
    if (existing) {
      batch(() => {
        if (existing.id !== tabId || existing.file !== file) {
          setTabs(prev => prev.map(t =>
            t === existing
              ? {
                  ...t,
                  id: tabId,
                  title: file.filename,
                  subtitle: file.container_type,
                  file,
                }
              : t,
          ));
        }
        setActiveTabId(tabId);
        setViewMode("info");
      });
      return;
    }
    
    // Create new tab
    const newTab: CenterTab = {
      id: tabId,
      type: "evidence",
      title: file.filename,
      subtitle: file.container_type,
      file,
      closable: true,
    };
    
    batch(() => {
      setTabs(prev => [...prev, newTab]);
      setActiveTabId(tabId);
      setViewMode("info");
    });
  };

  // Open a case document as a tab
  const openCaseDocument = (doc: CaseDocument) => {
    const tabId = generateTabId("document", doc.path);
    
    // Clear recently closed when opening any item
    if (recentlyClosed().size > 0) {
      setRecentlyClosed(new Set<string>());
    }
    
    const existing = tabs().find(t => t.id === tabId);
    if (existing) {
      batch(() => {
        setActiveTabId(tabId);
        setViewMode("document");
      });
      return;
    }
    
    // Create entry for the viewer
    const documentEntry = createDocumentEntry(doc);
    
    const newTab: CenterTab = {
      id: tabId,
      type: "document",
      title: doc.filename,
      documentPath: doc.path,
      documentEntry,
      closable: true,
    };
    
    batch(() => {
      setTabs(prev => [...prev, newTab]);
      setActiveTabId(tabId);
      setViewMode("document");
    });
  };

  // Open a container entry (file inside a container) as a tab
  const openContainerEntry = (entry: SelectedEntry) => {
    if (entry.isDir) return; // Don't open directories as tabs
    
    const tabId = generateEntryTabId(entry);
    
    // Clear recently closed when opening any item
    if (recentlyClosed().size > 0) {
      setRecentlyClosed(new Set<string>());
    }
    
    const existing = tabs().find(t => t.id === tabId);
    if (existing) {
      batch(() => {
        setActiveTabId(tabId);
        setViewMode("document");
      });
      return;
    }
    
    const newTab: CenterTab = {
      id: tabId,
      type: "entry",
      title: entry.name,
      subtitle: getBasename(entry.containerPath),
      entry,
      closable: true,
    };
    
    batch(() => {
      setTabs(prev => [...prev, newTab]);
      setActiveTabId(tabId);
      setViewMode("document");
    });
  };

  // Open a processed database as a tab
  const openProcessedDatabase = (db: ProcessedDatabase) => {
    const tabId = generateTabId("processed", db.path);
    
    // Clear recently closed when opening any item
    if (recentlyClosed().size > 0) {
      setRecentlyClosed(new Set<string>());
    }
    
    const existing = tabs().find(t => t.id === tabId);
    if (existing) {
      batch(() => { setActiveTabId(tabId); });
      return;
    }
    
    const newTab: CenterTab = {
      id: tabId,
      type: "processed",
      title: db.name || db.case_name || "Database",
      subtitle: db.db_type,
      processedDb: db,
      closable: true,
    };
    
    batch(() => {
      setTabs(prev => [...prev, newTab]);
      setActiveTabId(tabId);
    });
  };

  // Open the export tab
  const openExportTab = () => {
    const tabId = "__export__";
    
    // Clear recently closed when opening any item
    if (recentlyClosed().size > 0) {
      setRecentlyClosed(new Set<string>());
    }
    
    const existing = tabs().find(t => t.id === tabId);
    if (existing) {
      batch(() => {
        setActiveTabId(tabId);
        setViewMode("export");
      });
      return;
    }
    
    const newTab: CenterTab = {
      id: tabId,
      type: "export",
      title: "Acquire & Export",
      closable: true,
    };
    
    batch(() => {
      setTabs(prev => [...prev, newTab]);
      setActiveTabId(tabId);
      setViewMode("export");
    });
  };

  // Open an evidence collection form as a tab
  const openEvidenceCollection = (collectionId?: string, readOnly?: boolean) => {
    const tabId = collectionId ? `collection:${collectionId}` : "__collection_new__";
    
    // Clear recently closed when opening any item
    if (recentlyClosed().size > 0) {
      setRecentlyClosed(new Set<string>());
    }
    
    const existing = tabs().find(t => t.id === tabId);
    if (existing) {
      batch(() => { setActiveTabId(tabId); });
      return;
    }
    
    const newTab: CenterTab = {
      id: tabId,
      type: "collection",
      title: collectionId ? "Evidence Collection" : "New Collection",
      subtitle: readOnly ? "Review" : undefined,
      collectionId,
      collectionReadOnly: readOnly ?? false,
      collectionListView: false,
      closable: true,
    };
    
    batch(() => {
      setTabs(prev => [...prev, newTab]);
      setActiveTabId(tabId);
    });
  };

  // Open the evidence collection list/browse view as a tab
  const openEvidenceCollectionList = () => {
    const tabId = "__collection_list__";
    
    // Clear recently closed when opening any item
    if (recentlyClosed().size > 0) {
      setRecentlyClosed(new Set<string>());
    }
    
    const existing = tabs().find(t => t.id === tabId);
    if (existing) {
      batch(() => { setActiveTabId(tabId); });
      return;
    }
    
    const newTab: CenterTab = {
      id: tabId,
      type: "collection",
      title: "Evidence Collections",
      collectionListView: true,
      closable: true,
    };
    
    batch(() => {
      setTabs(prev => [...prev, newTab]);
      setActiveTabId(tabId);
    });
  };

  // Open the help tab
  const openHelpTab = () => {
    const tabId = "__help__";

    // Clear recently closed when opening any item
    if (recentlyClosed().size > 0) {
      setRecentlyClosed(new Set<string>());
    }

    const existing = tabs().find(t => t.id === tabId);
    if (existing) {
      batch(() => { setActiveTabId(tabId); });
      return;
    }

    const newTab: CenterTab = {
      id: tabId,
      type: "help",
      title: "Help & Documentation",
      closable: true,
    };

    batch(() => {
      setTabs(prev => [...prev, newTab]);
      setActiveTabId(tabId);
    });
  };

  function imagePath(tab: CenterTab) {
    if (tab.type === "evidence") return tab.file?.path;
    if (tab.type === "entry" && !tab.entry?.isDiskFile) return tab.entry?.containerPath;
    return undefined;
  }

  function releaseReaders(closed: CenterTab[], remaining: CenterTab[]) {
    if (!isTauri) return;
    const active = new Set(remaining.map(imagePath));
    for (const containerPath of new Set(closed.map(imagePath))) {
      if (!containerPath || active.has(containerPath)) continue;
      void native.vfsCloseContainer({ containerPath }).catch((error) => {
        log.warn("Could not release cached image readers", error);
      });
    }
  }

  // Close a tab
  const closeTab = (tabId: string) => {
    const currentTabs = tabs();
    const tabIndex = currentTabs.findIndex(t => t.id === tabId);
    if (tabIndex === -1) return;
    
    // Mark as recently closed
    setRecentlyClosed(prev => new Set([...prev, tabId]));
    
    // Remove the tab and select another atomically
    const newTabs = currentTabs.filter(t => t.id !== tabId);
    releaseReaders([currentTabs[tabIndex]], newTabs);
    batch(() => {
      setTabs(newTabs);
      if (activeTabId() === tabId) {
        if (newTabs.length > 0) {
          const newIndex = Math.min(tabIndex, newTabs.length - 1);
          const newActiveTab = newTabs[newIndex];
          setActiveTabId(newActiveTab.id);
          setViewMode(viewModeForTab(newActiveTab));
        } else {
          setActiveTabId(null);
          setViewMode("info");
        }
      }
    });
  };

  // Close all tabs
  const closeAllTabs = () => {
    const closedIds = tabs().map(t => t.id);
    releaseReaders(tabs(), []);
    setRecentlyClosed(prev => new Set([...prev, ...closedIds]));
    batch(() => {
      setTabs([]);
      setActiveTabId(null);
      setViewMode("info");
    });
  };

  // Clear recently closed tracking
  const clearRecentlyClosed = () => {
    setRecentlyClosed(new Set<string>());
  };

  return {
    tabs,
    setTabs,
    activeTabId,
    setActiveTabId,
    viewMode,
    setViewMode,
    activeTab,
    activeTabType,
    openEvidenceFile,
    openCaseDocument,
    openContainerEntry,
    openProcessedDatabase,
    openExportTab,
    openEvidenceCollection,
    openEvidenceCollectionList,
    openHelpTab,
    closeTab,
    closeAllTabs,
    recentlyClosed,
    clearRecentlyClosed,
  };
}

export type { CenterTab, CenterTabType, CenterPaneViewMode };
