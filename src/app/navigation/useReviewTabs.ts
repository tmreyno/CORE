// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal, createEffect, createMemo, on, batch } from "solid-js";
import { TextPositions } from "@/features/projects/state/reviewWorkspace";
import { useCenterPaneTabs } from "@/hooks";
import type { ViewerMetadata } from "@/types/viewerMetadata";
import type { Workspace } from "@/app/layout/useWorkspace";
import type { AppServices } from "@/app/useAppServices";
import { log } from "@/app/appLog";

export function useReviewTabs({ services, workspace, reviewChanged }: {
  workspace: Workspace;
  services: AppServices;
  reviewChanged: () => void;
}) {
  const { entryContentViewMode, setEntryContentViewMode } = workspace.views;
  const { workspaceOwner, restoredWorkspace, setOverview, setReportsVisible, setViewerMetadata } = workspace;
  const { fileManager, t0 } = services;

  // ===========================================================================
  // Unified Center Pane Tabs - new unified tab management
  // ===========================================================================
  const centerPaneTabs = useCenterPaneTabs();
  const [trail, setTrail] = createSignal<string[]>([]);
  const [cursor, setCursor] = createSignal(-1);
  const textPositions = new TextPositions(()=>reviewChanged());
  const reviewModes = new Map<string, ReturnType<typeof entryContentViewMode>>();
  createEffect(on(workspaceOwner, () => {
    setTrail([]); setCursor(-1); reviewModes.clear(); textPositions.clear();
    const saved = restoredWorkspace();
    saved?.positions.forEach(([key,pos])=>textPositions.set(key,pos));
    saved?.modes.forEach(([id,mode])=>reviewModes.set(id,mode));
  }));
  createEffect(on(centerPaneTabs.activeTabId, id => {
    if (!id) return;
    setOverview(false);
    setReportsVisible(false);
    if (trail()[cursor()] === id) return;
    const next = [...trail().slice(0, cursor() + 1), id].slice(-100);
    setTrail(next);
    setCursor(next.length - 1);
  }));
  const adjacent = (direction: number) => {
    const open = new Set(centerPaneTabs.tabs().map(tab => tab.id));
    for (let i = cursor() + direction; i >= 0 && i < trail().length; i += direction) {
      if (open.has(trail()[i]) && trail()[i] !== centerPaneTabs.activeTabId()) return i;
    }
    return -1;
  };
  const activateTab = (id: string) => {
    const tab = centerPaneTabs.tabs().find(item => item.id === id);
    if (!tab) return;
    batch(() => {
      setOverview(false);
      setReportsVisible(false);
      const parent = tab.file ?? fileManager.discoveredFiles().find(file => file.path === tab.entry?.containerPath);
      if (parent) fileManager.setActiveFile(parent);
      if (tab.entry || tab.documentEntry) setEntryContentViewMode(reviewModes.get(id) ?? "auto");
      centerPaneTabs.setActiveTabId(id);
      centerPaneTabs.setViewMode(tab.type === "export" ? "export" : tab.entry || tab.documentEntry ? "document" : "info");
    });
  };
  // Closing the active tab also changes the parent evidence and viewer mode.
  // Keep these updates atomic so the incoming viewer never sees the old source.
  const closeInvestigationTab = (id: string) => {
    const active = centerPaneTabs.activeTabId() === id;
    batch(() => {
      centerPaneTabs.closeTab(id);
      const next = centerPaneTabs.activeTabId();
      if (active && next) activateTab(next);
    });
  };
  const travel = (direction: number) => {
    const index = adjacent(direction);
    if (index < 0) return;
    setCursor(index);
    activateTab(trail()[index]);
  };
  const activeViewerEntryKey = createMemo(() => {
    const tab = centerPaneTabs.activeTab();
    if (tab?.type === "entry" && tab.entry) {
      return `${tab.entry.containerPath}::${tab.entry.entryPath}`;
    }
    if (tab?.type === "document" && tab.documentEntry) {
      return `${tab.documentEntry.containerPath}::${tab.documentEntry.entryPath}`;
    }
    return null;
  });

  const metadataEntryKey = (metadata: ViewerMetadata) => {
    const path = metadata.fileInfo.path;
    const containerPath = metadata.fileInfo.containerPath ?? path;
    return `${containerPath}::${path}`;
  };

  const setActiveViewerMetadata = (metadata: ViewerMetadata | null) => {
    if (!metadata) {
      setViewerMetadata(null);
      return;
    }

    const expectedKey = activeViewerEntryKey();
    if (!expectedKey || metadataEntryKey(metadata) !== expectedKey) {
      log.debug("Ignoring metadata from inactive viewer tab:", metadata.fileInfo.path);
      return;
    }

    setViewerMetadata(metadata);
  };

  // Quick Actions Bar visibility (hidden by default, toggled via title bar button)
  const [showQuickActions, setShowQuickActions] = createSignal(false);
  log.debug(`Center pane tabs & quick-actions ready (+${(performance.now() - t0).toFixed(1)}ms)`);

  return {
    centerPaneTabs, activeViewerEntryKey, reviewModes, textPositions, activateTab, setShowQuickActions,
    closeInvestigationTab, showQuickActions, adjacent, travel, setActiveViewerMetadata,
  };
}

export type ReviewTabs = ReturnType<typeof useReviewTabs>;
