// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal, createEffect, on } from "solid-js";
import { createSearchHandlers, useActivityLogging } from "@/hooks";
import { createContextMenu, useTour, DEFAULT_TOUR_STEPS, useDragDrop } from "@/components";
import { entryTarget } from "@/features/bookmarks/components/bookmarks/entryTarget";
import type { ExaminationFocus } from "@/features/examination/components/navigation";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree";
import { getPreference } from "@/features/settings/components/preferences";
import type { AppServices } from "@/app/useAppServices";
import type { Workspace } from "@/app/layout/useWorkspace";
import type { ReviewTabs } from "@/app/navigation/useReviewTabs";
import { log } from "@/app/appLog";
import type { AcquisitionState } from "@/app/useAcquisitionState";

export function useViewerActions({ services, workspace, acquisition, tabs, openReviewFile, addSources }: {
  services: AppServices;
  workspace: Workspace;
  tabs: ReviewTabs;
  acquisition: AcquisitionState;
  openReviewFile: (entry: SelectedEntry, focus?: ExaminationFocus) => void;
  addSources: (paths: string[]) => Promise<unknown>;
}) {
  const { fileManager, toast, hashManager, projectManager } = services;
  const { setHexMetadata, setCurrentViewMode, setSelectedContainerEntry, setHexNavigator } = workspace.views;
  const { setViewerMetadata, setLinkedDataNodes, setSearchInitialQuery } = workspace;
  const { setShowSearchPanel } = workspace.modals;
  const { centerPaneTabs, activeViewerEntryKey } = tabs;
  const { activities } = acquisition;

  // ===========================================================================
  // Effects - View State Synchronization
  // ===========================================================================

  // Clear metadata when active file changes
  createEffect(() => {
    void fileManager.activeFile();
    setHexMetadata(null);
    setCurrentViewMode("info");
    setSelectedContainerEntry(null);
  });

  // Clear viewer metadata when switching away from entry/document tabs
  createEffect(() => {
    const tabType = centerPaneTabs.activeTabType();
    if (tabType !== "entry" && tabType !== "document") {
      setViewerMetadata(null);
    }
    if (tabType !== "collection") {
      setLinkedDataNodes([]);
    }
  });

  // Clear viewer metadata immediately when switching between entry/document tabs.
  createEffect(on(
    () => activeViewerEntryKey(),
    () => setViewerMetadata(null),
  ));

  // Auto-verify hashes when a file becomes active (if preference enabled)
  const autoVerifiedFiles = new Set<string>();
  let autoHashWarningShown = false;
  createEffect(on(
    () => fileManager.activeFile(),
    (active) => {
      if (!active || !getPreference("autoVerifyHashes")) return;

      // Show a one-time warning per session that auto-hashing is on
      if (!autoHashWarningShown) {
        autoHashWarningShown = true;
        toast.warning(
          "Auto-hash enabled",
          "Files are hashed automatically on selection. This can slow down evidence viewing. Disable in Settings \u2192 Behavior."
        );
      }

      // Only auto-verify once per file per session
      if (autoVerifiedFiles.has(active.path)) return;

      autoVerifiedFiles.add(active.path);
      log.debug(`Auto-verifying: ${active.path}`);
      hashManager.hashSingleFile(active);
    },
    { defer: true }
  ));

  // Note: Export view mode is handled by DetailPanel via requestViewMode prop
  // DetailPanel will call onViewModeRequestHandled() when it processes the request
  // Do NOT clear requestViewMode here - it creates a race condition

  // ===========================================================================
  // Activity Logging Effects (extracted to useActivityLogging hook)
  // ===========================================================================

  useActivityLogging({ fileManager, hashManager, projectManager, activities, tabs: centerPaneTabs.tabs });

  // ===========================================================================
  // Handler Functions
  // ===========================================================================

  const handleHexNavigatorReady = (nav: (offset: number, size?: number) => void) => {
    setHexNavigator(() => nav);
  };

  // Search handlers from useAppActions
  const { handleSearch, handleSearchResultSelect } = createSearchHandlers({
    onOpenEntry: openReviewFile,
    fileManager,
    projectManager,
    onOpenEvidenceFile: centerPaneTabs.openEvidenceFile,
  });

  // ── Text selection actions (from viewer right-click) ──────────────────

  const [bookmarkEntry, setBookmarkEntry] = createSignal<SelectedEntry>();
  const handleBookmarkSelection = (selectedText: string, entryPath: string, entryName: string) => {
    const entry = centerPaneTabs.activeTab()?.entry;
    const target = entry && entry.entryPath === entryPath ? entryTarget(entry) : undefined;
    const truncated = selectedText.length > 60 ? selectedText.slice(0, 60) + "…" : selectedText;
    projectManager.addBookmark({
      target_type: "file",
      target_path: target?.target_path ?? entryPath,
      name: truncated,
      notes: selectedText,
      context: { ...target?.context, selectedText, entryName },
    });
    toast.success("Selection bookmarked", truncated);
  };

  const handleNoteFromSelection = (selectedText: string, entryPath: string, entryName: string) => {
    const entry = centerPaneTabs.activeTab()?.entry;
    const target = entry?.entryPath === entryPath ? entryTarget(entry) : { target_path: entryPath };
    projectManager.addNote({
      target_type: "file",
      ...target,
      title: `Selection from ${entryName}`,
      content: selectedText,
    });
    toast.success("Note created from selection", `${selectedText.length} characters`);
  };

  const handleSearchSelection = (selectedText: string) => {
    setSearchInitialQuery(selectedText);
    setShowSearchPanel(true);
  };

  // Tour hook for guided onboarding
  const tour = useTour({
    steps: DEFAULT_TOUR_STEPS,
    storageKey: "ffx-tour-completed",
    autoStart: false,
    onComplete: () => {
      toast.success("Tour completed! Press ? for keyboard shortcuts.");
    },
    onSkip: () => {
      toast.info("Tour skipped. Press ? for help anytime.");
    }
  });

  // Drag and drop for file import
  let appContainerRef: HTMLDivElement | undefined;
  const dragDrop = useDragDrop(
    () => appContainerRef,
    {
      accept: [".e01", ".E01", ".ad1", ".AD1", ".l01", ".L01", ".raw", ".img", ".dd", ".zip", ".7z", ".tar", ".gz"],
      multiple: true,
      allowDirectories: true,
      onDrop: async (_files, paths) => {
        if (paths && paths.length > 0) {
          await addSources(paths);
        } else {
          toast.info("File paths not available - please use the browse button");
        }
      }
    }
  );

  // Context menu state
  const fileContextMenu = createContextMenu();
  const saveContextMenu = createContextMenu();
  const setContainerRef = (element: HTMLDivElement) => { appContainerRef = element; };

  return {
    setBookmarkEntry, tour, handleHexNavigatorReady, setContainerRef, dragDrop, bookmarkEntry,
    handleSearch, handleSearchResultSelect, fileContextMenu, saveContextMenu, handleBookmarkSelection,
    handleNoteFromSelection, handleSearchSelection,
  };
}

export type ViewerActions = ReturnType<typeof useViewerActions>;
