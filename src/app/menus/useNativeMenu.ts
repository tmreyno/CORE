// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { cleanupPreviewCache, collectSupportLogs } from "@/app/api/desktop";
import { save } from "@tauri-apps/plugin-dialog";
import { useMenuActions } from "@/hooks";
import { isTauri } from "@/utils/platform";
import { zoomIn, zoomOut, zoomReset } from "@/utils/zoom";
import type { ProjectWorkflow } from "@/app/lifecycle/useProjectWorkflow";
import type { Workspace } from "@/app/layout/useWorkspace";
import type { Investigation } from "@/app/navigation/useInvestigation";
import type { ReviewTabs } from "@/app/navigation/useReviewTabs";
import type { ExportNavigation } from "@/app/navigation/useExportNavigation";
import type { AppServices } from "@/app/useAppServices";
import type { ViewerActions } from "@/app/navigation/useViewerActions";
import { log } from "@/app/appLog";

export function useNativeMenu({ services, workspace, tabs, sources, viewer, projects, navigation }: {
  projects: ProjectWorkflow;
  workspace: Workspace;
  navigation: Investigation;
  tabs: ReviewTabs;
  sources: ExportNavigation;
  services: AppServices;
  viewer: ViewerActions;
}) {
  const {
    handleLoadProject, handleOpenDirectory, handleSaveProject, handleSaveProjectAs, handleCloseProject,
    handleNewProject, handleScanEvidence,
  } = projects;
  const { setCollapsed: setLeftCollapsed } = workspace.panels.left;
  const { setCollapsed: setRightCollapsed } = workspace.panels.right;
  const {
    setShowShortcutsModal, setShowCommandPalette, setShowSettingsPanel, setShowWelcomeModal,
    setShowUpdateModal, setShowMergeWizard, setShowImportWizard, setShowRecoveryModal,
  } = workspace.modals;
  const { showPanel } = workspace;
  const { setCurrentViewMode } = workspace.views;
  const { actions, handleHashActive } = navigation;
  const { setShowQuickActions, centerPaneTabs, closeInvestigationTab } = tabs;
  const { openGuide } = sources;
  const { projectManager, toast, themeActions, fileManager, t0 } = services;
  const { tour } = viewer;

  // ===========================================================================
  // Native Menu Actions — handles events from macOS/Windows menu bar
  // ===========================================================================
  useMenuActions({
    onOpenProject: handleLoadProject,
    onOpenDirectory: handleOpenDirectory,
    onSaveProject: handleSaveProject,
    onSaveProjectAs: handleSaveProjectAs,
    onCloseProject: () => { void handleCloseProject(); },
    onToggleSidebar: () => setLeftCollapsed((prev) => !prev),
    onToggleRightPanel: () => setRightCollapsed((prev) => !prev),
    onKeyboardShortcuts: () => setShowShortcutsModal(true),
    onCommandPalette: () => setShowCommandPalette(true),
    onNewProject: handleNewProject,
    onExport: actions.export_selected.run,
    onGenerateReport: actions.generate_report.run,
    onScanEvidence: () => handleScanEvidence(),
    onToggleQuickActions: () => setShowQuickActions((prev) => !prev),
    onShowEvidence: () => showPanel("evidence"),
    onShowCaseDocs: () => showPanel("casedocs"),
    onShowProcessed: () => showPanel("processed"),
    onEvidenceCollection: actions.evidence_collection.run,
    onSearchEvidence: actions.open_search.run,
    onSettings: () => setShowSettingsPanel(true),
    onCloseAllTabs: () => centerPaneTabs.closeAllTabs(),
    onHashAll: actions.hash_all.run,
    onEvidenceCollectionList: actions.collection_list.run,
    onUserGuide: openGuide,
    onWelcomeScreen: () => setShowWelcomeModal(true),
    onCloseActiveTab: () => {
      const tabId = centerPaneTabs.activeTabId();
      if (tabId) closeInvestigationTab(tabId);
    },
    onToggleAutoSave: () => {
      const enabled = !projectManager.autoSaveEnabled();
      projectManager.setAutoSaveEnabled(enabled);
      if (enabled) {
        projectManager.startAutoSave();
      } else {
        projectManager.stopAutoSave();
      }
      toast.info(enabled ? "Auto-save enabled" : "Auto-save disabled");
    },
    onHashSelected: actions.hash_selected.run,
    onHashActive: handleHashActive,
    onStartTour: () => tour.start(),
    onShowDashboard: () => showPanel("dashboard"),
    onShowActivity: () => showPanel("activity"),
    onShowBookmarks: actions.show_bookmarks.run,
    onViewInfo: () => setCurrentViewMode("info"),
    onViewHex: () => setCurrentViewMode("hex"),
    onViewText: () => setCurrentViewMode("text"),
    onCycleTheme: () => themeActions.cycleTheme(),
    onSelectAllEvidence: actions.select_all.run,
    onDeduplication: actions.deduplication.run,
    onLoadAllInfo: () => fileManager.loadAllInfo(),
    onCleanCache: async () => {
      try {
        await cleanupPreviewCache();
        toast.success("Cache cleaned", "Preview cache cleared successfully");
      } catch (err) {
        toast.error("Failed to clean cache", String(err));
      }
    },
    onCheckForUpdates: () => setShowUpdateModal(true),
    onMergeProjects: () => setShowMergeWizard(true),
    onImportAcquisitions: () => setShowImportWizard(true),
    onProjectRecovery: () => { if (projectManager.hasProject()) setShowRecoveryModal(true); },
    onCollectLogs: async () => {
      if (!isTauri) {
        toast.error(
          "Log Collection Unavailable",
          "Support log collection is available in the desktop app.",
        );
        return;
      }

      try {
        const datePart = new Date().toISOString().slice(0, 10);
        const path = await save({
          title: "Save Support Logs",
          defaultPath: `core-ffx-logs-${datePart}.zip`,
          filters: [{ name: "ZIP Archive", extensions: ["zip"] }],
        });
        if (!path) return;
        const result = await collectSupportLogs(path);
        toast.success("Logs Collected", result);
      } catch (err) {
        toast.error("Log Collection Failed", err instanceof Error ? err.message : String(err));
      }
    },
    onZoomIn: zoomIn,
    onZoomOut: zoomOut,
    onZoomReset: zoomReset,
  });
  log.info(`App component initialization complete (+${(performance.now() - t0).toFixed(1)}ms)`);
}
