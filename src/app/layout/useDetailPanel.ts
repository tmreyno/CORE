// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createMemo } from "solid-js";
import type { DiscoveredFile } from "@/types";
import type { ReviewTabs } from "@/app/navigation/useReviewTabs";
import type { AppServices } from "@/app/useAppServices";
import type { Workspace } from "@/app/layout/useWorkspace";
import type { ViewerActions } from "@/app/navigation/useViewerActions";
import type { AppStatus } from "@/app/layout/useAppStatus";
import { log } from "@/app/appLog";
import type { Investigation } from "@/app/navigation/useInvestigation";

export function useDetailPanel({ services, workspace, tabs, progress, viewer, navigation }: {
  tabs: ReviewTabs;
  services: AppServices;
  workspace: Workspace;
  viewer: ViewerActions;
  progress: AppStatus;
  navigation: Investigation;
}) {
  const { centerPaneTabs } = tabs;
  const { fileManager, hashManager } = services;
  const {
    setOpenTabs, setHexMetadata, setCurrentViewMode, requestViewMode, setRequestViewMode,
  } = workspace.views;
  const { handleHexNavigatorReady } = viewer;
  const { breadcrumbItems } = progress;
  const { entryNav } = navigation;

  // Shared DetailPanel props builder — avoids duplicating ~25 props across tab and fallback views
  const activeCenterEvidenceFile = createMemo(() => {
    const tab = centerPaneTabs.activeTab();
    return tab?.type === "evidence" ? tab.file ?? null : null;
  });

  const sharedDetailPanelProps = (activeFile: DiscoveredFile) => ({
    activeFile,
    fileInfoMap: fileManager.fileInfoMap,
    fileStatusMap: fileManager.fileStatusMap,
    fileHashMap: hashManager.fileHashMap,
    hashHistory: hashManager.hashHistory,
    tree: fileManager.tree(),
    filteredTree: fileManager.filteredTree(),
    treeFilter: fileManager.treeFilter(),
    onTreeFilterChange: (filter: string) => fileManager.setTreeFilter(filter),
    selectedHashAlgorithm: hashManager.selectedHashAlgorithm(),
    storedHashesGetter: hashManager.getAllStoredHashesSorted,
    busy: fileManager.busy(),
    onLoadInfo: (file: DiscoveredFile) => fileManager.loadFileInfo(file, true),
    formatHashDate: hashManager.formatHashDate,
    onTabSelect: (file: DiscoveredFile | null) => file && centerPaneTabs.openEvidenceFile(file),
    onTabsChange: (tabs: import("@/components").OpenTab[]) => setOpenTabs(tabs),
    onMetadataLoaded: setHexMetadata,
    onViewModeChange: setCurrentViewMode,
    onHexNavigatorReady: handleHexNavigatorReady,
    requestViewMode: requestViewMode(),
    onViewModeRequestHandled: () => setRequestViewMode(null),
    breadcrumbItems: breadcrumbItems(),
    onBreadcrumbNavigate: (path: string) => {
      log.debug(`Breadcrumb navigate to: ${path}`);
      const matchingFile = fileManager.discoveredFiles().find(f =>
        path.startsWith(f.path) || f.path.includes(path)
      );
      if (matchingFile) {
        entryNav.handleSelectEvidenceFile(matchingFile);
      }
    },
    scanDir: fileManager.scanDir(),
    selectedFiles: fileManager.discoveredFiles().filter(f =>
      fileManager.selectedFiles().has(f.path)
    ),
    onHashComputed: (entries: import("@/types").HashHistoryEntry[]) => {
      hashManager.addTransferHashesToHistory(entries);
    },
  });

  return { activeCenterEvidenceFile, sharedDetailPanelProps };
}

export type DetailPanel = ReturnType<typeof useDetailPanel>;
