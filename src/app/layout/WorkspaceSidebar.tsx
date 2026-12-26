// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Show } from "solid-js";
import { writeTextFile } from "@/app/api/desktop";
import { save } from "@tauri-apps/plugin-dialog";
import { Sidebar } from "@/components";
import { isTauri } from "@/utils/platform";
import type { AppShellState } from "../useAppShell";

export function WorkspaceSidebar(props: { shell: AppShellState }) {
  const { services, workspace, acquisition, tabs, sources, progress, projects, navigation } = props.shell;
  const { isAcquireBrowse } = acquisition;
  const { leftPanelTab, leftPanelMode, setLeftPanelMode } = workspace.leftPanel;
  const { showPanel, setInitialReportType, reportsVisible, setOverview, setReportsVisible } = workspace;
  const { collapsed: leftCollapsed, setCollapsed: setLeftCollapsed } = workspace.panels.left;
  const {
    setShowReportWizard, setShowSettingsPanel, setShowCommandPalette, setShowShortcutsModal,
    setShowPerformancePanel,
  } = workspace.modals;
  const { setCollapsed: setRightCollapsed } = workspace.panels.right;
  const { fileManager, projectManager, workspaceMode, toast, themeActions } = services;
  const { actions, handleLocationSelect } = navigation;
  const { openGuide } = sources;
  const { handleScanEvidence, refreshDocuments } = projects;
  const { stableCaseDocsPath } = progress;
  const { setShowQuickActions } = tabs;

  return (
    <>
      <Show when={!isAcquireBrowse()}>
      <Sidebar
        activeTab={leftPanelTab}
        onTabChange={showPanel}
        collapsed={leftCollapsed}
        viewMode={leftPanelMode}
        onViewModeChange={(mode) => { setLeftCollapsed(false); setLeftPanelMode(mode); }}
        busy={fileManager.busy}
        hasEvidence={() => !!fileManager.scanDir()}
        hasDiscoveredFiles={() => fileManager.discoveredFiles().length > 0}
        hasProject={() => !!projectManager.hasProject()}
        bookmarkCount={projectManager.bookmarkCount}
        noteCount={projectManager.noteCount}
        isModuleEnabled={workspaceMode.isModuleEnabled}
        onExport={actions.export_selected.run}
        onReport={actions.generate_report.run}
        onReportType={(type: string) => { if (projectManager.hasProject()) { setInitialReportType(type as import("@/features/reporting/components/report/types").ReportType); setShowReportWizard(true); } }}
        onExportSelected={actions.export_selected.run}
        onClearBookmarks={() => {
          const count = projectManager.bookmarkCount();
          if (count === 0) return;
          if (confirm(`Remove all ${count} bookmarks? This cannot be undone.`)) {
            projectManager.clearBookmarks();
            toast.success("Bookmarks Cleared", `Removed ${count} bookmarks`);
          }
        }}
        onExportBookmarks={async () => {
          const proj = projectManager.project();
          if (!proj?.bookmarks?.length) return;
          if (!isTauri) {
            toast.error(
              "Bookmark Export Unavailable",
              "Bookmark export file saving is available in the desktop app.",
            );
            return;
          }

          try {
            const path = await save({
              title: "Export Bookmarks",
              defaultPath: `bookmarks.json`,
              filters: [{ name: "JSON", extensions: ["json"] }],
            });
            if (!path) return;
            const content = JSON.stringify(proj.bookmarks, null, 2);
            await writeTextFile(path, content);
            toast.success("Bookmarks Exported", `${proj.bookmarks.length} bookmarks saved`);
          } catch (err) {
            toast.error("Export Failed", err instanceof Error ? err.message : String(err));
          }
        }}
        onSearch={actions.open_search.run}
        onSettings={() => setShowSettingsPanel(true)}
        onCommandPalette={() => setShowCommandPalette(true)}
        collectionMode={workspaceMode.activeMode().id === "collection"}
        reportsActive={reportsVisible()}
        onHistory={() => { setOverview(false); setReportsVisible(true); }}
        onHelp={openGuide}
        onShortcuts={() => setShowShortcutsModal(true)}
        onEvidenceCollection={actions.evidence_collection.run}
        onEvidenceCollectionList={actions.collection_list.run}
        onScanEvidence={() => handleScanEvidence()}
        onSelectAllEvidence={actions.select_all.run}
        onLoadAllInfo={() => fileManager.loadAllInfo()}
        onDeduplication={actions.deduplication.run}
        onRefreshProcessed={() => {
          const path = projectManager.projectLocations()?.processed_db_path;
          if (path) void handleLocationSelect(path, "processed");
          else toast.info("Choose a processed database folder in project locations first");
        }}
        onRefreshCaseDocs={() => refreshDocuments(stableCaseDocsPath())}
        onToggleSidebar={() => setLeftCollapsed((prev) => !prev)}
        onToggleRightPanel={() => setRightCollapsed((prev) => !prev)}
        onToggleQuickActions={() => setShowQuickActions((prev) => !prev)}
        onOpenHelpTab={openGuide}
        onShowPerformance={() => setShowPerformancePanel(true)}
        theme={themeActions.theme}
        resolvedTheme={themeActions.resolvedTheme}
        cycleTheme={themeActions.cycleTheme}
      />
      </Show>
    </>
  );
}
