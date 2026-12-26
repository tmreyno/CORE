// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { integrityTarget } from "@/features/bookmarks/components/bookmarks/entryTarget";
import { CoverageDashboard } from "@/features/projects/components/project-dashboard/CoverageDashboard";
import { useKeyboardHandler, createCommandPaletteActions } from "@/hooks";
import { isAcquireEdition, isFullEdition } from "@/utils/edition";
import { isTauri } from "@/utils/platform";
import { log } from "@/app/appLog";
import type { Investigation } from "@/app/navigation/useInvestigation";
import type { Workspace } from "@/app/layout/useWorkspace";
import type { ProjectWorkflow } from "@/app/lifecycle/useProjectWorkflow";
import type { AppServices } from "@/app/useAppServices";
import type { AcquisitionState } from "@/app/useAcquisitionState";
import type { ExportNavigation } from "@/app/navigation/useExportNavigation";
import type { ReviewTabs } from "@/app/navigation/useReviewTabs";

export function useShortcuts({ services, workspace, acquisition, tabs, sources, projects, navigation }: {
  navigation: Investigation;
  workspace: Workspace;
  projects: ProjectWorkflow;
  services: AppServices;
  acquisition: AcquisitionState;
  sources: ExportNavigation;
  tabs: ReviewTabs;
}) {
  const { actions, entryNav, handleHashActive, activeHashEntry, reviewList, openReviewFile } = navigation;
  const {
    setShowCommandPalette, setShowSettingsPanel, setShowSearchPanel, setShowPerformancePanel,
    setShowShortcutsModal, setShowProjectWizard, setShowReportWizard, showCommandPalette,
    showShortcutsModal, setShowMergeWizard, setShowImportWizard,
  } = workspace.modals;
  const { showPanel, setBookmarkNotesTab, setSearchInitialSource, setSearchInitialQuery, availability, integrity } = workspace;
  const { setCurrentViewMode } = workspace.views;
  const { setCollapsed: setLeftCollapsed } = workspace.panels.left;
  const { setCollapsed: setRightCollapsed } = workspace.panels.right;
  const {
    handleLoadProject, handleNewProject, handleOpenDirectory, getSaveOptions, handleSaveProject,
    handleSaveProjectAs, handleScanEvidence, handleCloseProject,
  } = projects;
  const { history, toast, projectManager, fileManager, hashManager, themeActions, searchIndex } = services;
  const { acquireView, setAcquireView, isAcquireBrowse } = acquisition;
  const { openGuide } = sources;
  const { setShowQuickActions, centerPaneTabs, closeInvestigationTab } = tabs;

  // ===========================================================================
  // Keyboard Handler Hook - manages global shortcuts
  // ===========================================================================
  log.debug("Registering keyboard handler...");
  useKeyboardHandler({
    onBookmarkActive: actions.bookmark_add.run,
    onSearch: actions.open_search.run,
    onReport: actions.generate_report.run,
    setShowCommandPalette,
    setShowSettingsPanel,
    setShowSearchPanel,
    setShowPerformancePanel,
    setShowShortcutsModal,
    setShowProjectWizard,
    setShowReportWizard,
    onLoadProject: handleLoadProject,
    onNewProject: handleNewProject,
    onOpenDirectory: handleOpenDirectory,
    showCommandPalette,
    showShortcutsModal,
    history,
    toast,
    projectManager,
    buildSaveOptions: getSaveOptions,
    onSave: handleSaveProject,
    onSaveAs: handleSaveProjectAs,
    acquireView,
    setAcquireView,
    isAcquireEdition,
  });

  // Command palette actions - uses extracted factory
  const projectActionsForHome: import("@/features/workspace/components/layout/center-pane/types").ProjectActions = {
              coverage: isFullEdition() && isTauri ? () => (
                <CoverageDashboard files={fileManager.discoveredFiles()} index={searchIndex}
                  integrity={{
                    review: integrity, algorithm: hashManager.selectedHashAlgorithm,
                    checkPaths: availability.check,
                    compute: (file, algorithm, guard) => hashManager.hashSingleFile(file, algorithm, guard),
                    progress: path => {
                      const status=fileManager.fileStatusMap().get(path);
                      return status?.status==="hashing" ? status.progress : undefined;
                    },
                    openEntry: entry => { showPanel("evidence"); openReviewFile(entry); },
                    bookmark: (entry,note,checkedAt) => {
                      const target = integrityTarget(entry, checkedAt);
                      const existing = projectManager.project()?.bookmarks.some(b =>
                        b.target_path === target.target_path && b.context?.integrityCheckedAt === checkedAt &&
                        b.notes === note);
                      if(!existing) projectManager.addBookmark({
                        target_type: "file", name: "Read failure · " + entry.name, ...target,
                        notes: note, tags: ["Integrity"],
                      });
                      toast.success(existing?"Already bookmarked":"Bookmark saved",entry.name);
                    },
                  }}
                  reviews={reviewList()} hashes={hashManager.fileHashMap()} errors={hashManager.verificationErrors()}
                  offline={availability.offline()}
                  open={file => { showPanel("evidence"); void entryNav.handleSelectEvidenceFile(file); }}
                  inspect={(path, key) => {
                    setSearchInitialSource(path);
                    setSearchInitialQuery("coverage:" + key);
                    setShowSearchPanel(true);
                  }}/>
              ) : undefined,
              files: fileManager.discoveredFiles,
              busy: fileManager.busy,
              scanDir: fileManager.scanDir,
              onSelect: file => { showPanel("evidence"); entryNav.handleSelectEvidenceFile(file); },
              onScan: isTauri ? () => { showPanel("evidence"); void handleScanEvidence(); } : undefined,
              onBrowse: isAcquireBrowse() || isFullEdition()
                ? () => showPanel("evidence") : undefined,
              onActivity: isFullEdition()
                ? () => showPanel("activity") : undefined,
              onSearch: isFullEdition() ? actions.open_search.run : undefined,
              onReport: isFullEdition() ? actions.generate_report.run : undefined,
              onSaved: isFullEdition() ? () => { setBookmarkNotesTab("bookmarks"); showPanel("bookmarks"); } : undefined,
            };
  const paletteBindings: Record<string, typeof actions.hash_all> = {
    verify: actions.hash_all, "verify-selected": actions.hash_selected,
    report: actions.generate_report, search: actions.open_search, export: actions.export_selected,
    "evidence-collection": actions.evidence_collection, "evidence-collection-list": actions.collection_list,
    "show-bookmarks": actions.show_bookmarks, deduplication: actions.deduplication, settings: actions.open_settings,
  };
  const paletteDefaults = createCommandPaletteActions({
    fileManager,
    hashManager,
    setCurrentViewMode,
    setLeftCollapsed,
    setRightCollapsed,
    setShowReportWizard,
    setShowSettingsPanel,
    setShowShortcutsModal,
    setShowProjectWizard,
    setShowSearchPanel,
    hasProject: () => !!projectManager.hasProject(),
    onOpenEvidenceCollection: actions.evidence_collection.run,
    onOpenEvidenceCollectionList: actions.collection_list.run,
    onOpenDirectory: handleOpenDirectory,
    onOpenProject: handleLoadProject,
    onNewProject: handleNewProject,
    onCloseProject: () => { void handleCloseProject(); },
    onOpenHelp: openGuide,
    onOpenExport: actions.export_selected.run,
    onToggleQuickActions: () => setShowQuickActions((prev) => !prev),
    onHashActive: handleHashActive,
    hasHashTarget: () => !!activeHashEntry() || !!fileManager.activeFile(),
    onCycleTheme: () => themeActions.cycleTheme(),
    onShowDashboard: () => showPanel("dashboard"),
    onShowEvidence: () => showPanel("evidence"),
    onShowProcessed: () => showPanel("processed"),
    onShowCaseDocs: () => showPanel("casedocs"),
    onShowActivity: () => showPanel("activity"),
    onShowBookmarks: actions.show_bookmarks.run,
    onCloseActiveTab: () => {
      const tabId = centerPaneTabs.activeTabId();
      if (tabId) closeInvestigationTab(tabId);
    },
    onCloseAllTabs: () => centerPaneTabs.closeAllTabs(),
    onDeduplication: actions.deduplication.run,
    onShowPerformance: () => setShowPerformancePanel(true),
    setShowMergeWizard,
    setShowImportWizard,
  });

  return { paletteDefaults, paletteBindings, projectActionsForHome };
}

export type Shortcuts = ReturnType<typeof useShortcuts>;
