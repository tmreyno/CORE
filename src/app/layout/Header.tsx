// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Show } from "solid-js";
import { Toolbar } from "@/components";
import { QuickActionsBar } from "@/features/workspace/components/QuickActionsBar";
import { AppHeader } from "@/features/workspace/components/layout/AppHeader";
import { getDirname } from "@/utils/pathUtils";
import { isAcquireEdition } from "@/utils/edition";
import type { AppShellState } from "../useAppShell";

export function Header(props: { shell: AppShellState }) {
  const { services, workspace, tabs, progress, projects, navigation, lifecycle } = props.shell;
  const { headerProjectName } = progress;
  const {
    projectManager, fileManager, hashManager, processedDbManager, workspaceMode, workspaceProfiles,
  } = services;
  const { collapsed: leftCollapsed, setCollapsed: setLeftCollapsed } = workspace.panels.left;
  const { collapsed: rightCollapsed, setCollapsed: setRightCollapsed } = workspace.panels.right;
  const { caseDocumentsPath } = workspace.project;
  const { setShowSettingsPanel } = workspace.modals;
  const { showQuickActions, setShowQuickActions } = tabs;
  const { handleSaveProject, handleSaveProjectAs, handleScanEvidence, refreshDocuments } = projects;
  const { actions, handleLocationSelect, handleQuickAction } = navigation;
  const { isCompact } = lifecycle;

  return (
    <>
      {/* Header / Title Bar — hidden in Acquire mode */}
      <Show when={!isAcquireEdition()}>
        <AppHeader
          projectName={headerProjectName}
          projectModified={projectManager.modified}
          leftCollapsed={leftCollapsed}
          setLeftCollapsed={setLeftCollapsed}
          rightCollapsed={rightCollapsed}
          setRightCollapsed={setRightCollapsed}
          showQuickActions={showQuickActions}
          setShowQuickActions={setShowQuickActions}
        />
      </Show>

      {/* Toolbar — hidden in Acquire mode */}
      <Show when={!isAcquireEdition()}>
      <Toolbar
        scanDir={fileManager.scanDir()}
        onScanDirChange={(dir) => fileManager.setScanDir(dir)}
        selectedHashAlgorithm={hashManager.selectedHashAlgorithm()}
        onHashAlgorithmChange={(alg) => hashManager.setSelectedHashAlgorithm(alg)}
        selectedCount={fileManager.selectedCount()}
        discoveredCount={fileManager.discoveredFiles().length}
        busy={fileManager.busy()}
        onSave={handleSaveProject}
        onSaveAs={handleSaveProjectAs}
        autoSaveEnabled={projectManager.autoSaveEnabled}
        onAutoSaveToggle={() => {
          const newEnabled = !projectManager.autoSaveEnabled();
          projectManager.setAutoSaveEnabled(newEnabled);
          if (newEnabled) {
            projectManager.startAutoSave();
          } else {
            projectManager.stopAutoSave();
          }
        }}
        projectModified={projectManager.modified}
        onScan={() => handleScanEvidence()}
        onHashSelected={actions.hash_selected.run}
        onLoadAll={() => fileManager.loadAllInfo()}
        compact={isCompact()}
        evidencePath={() => projectManager.projectLocations()?.evidence_path ?? (projectManager.hasProject() ? (fileManager.scanDir() || null) : null)}
        processedDbPath={() => {
          const loc = projectManager.projectLocations()?.processed_db_path;
          if (loc) return loc;
          // Fallback: derive from loaded processed databases when project
          // locations haven't been set yet (older projects, first load)
          if (projectManager.hasProject()) {
            const dbs = processedDbManager.databases();
            if (dbs.length > 0) {
              const firstPath = dbs[0].path;
              const dir = getDirname(firstPath);
              return dir || firstPath;
            }
          }
          return null;
        }}
        caseDocumentsPath={() => projectManager.projectLocations()?.case_documents_path ?? (projectManager.hasProject() ? (caseDocumentsPath() ?? null) : null)}
        projectName={projectManager.projectName}
        onLocationSelect={(path, id) => id === "documents" ? refreshDocuments(path) : handleLocationSelect(path, id)}
        workspaceModeId={workspaceMode.activeMode().id}
        onWorkspaceModeChange={(modeId) => workspaceMode.setMode(modeId)}
        onOpenWorkspaceSettings={() => setShowSettingsPanel(true)}
        isModuleEnabled={(m) => workspaceMode.isModuleEnabled(m as import("@/features/settings/components/preferences").FeatureModule)}
      />
      </Show>

      {/* Quick Actions Bar - hidden by default, toggled via title bar ⚡ button */}
      <Show when={showQuickActions() && !isAcquireEdition()}>
        <QuickActionsBar
          actions={workspaceProfiles.currentProfile()?.quick_actions}
          compact={isCompact()}
          onAction={handleQuickAction}
          isModuleEnabled={(m) => workspaceMode.isModuleEnabled(m as import("@/features/settings/components/preferences").FeatureModule)}
        />
      </Show>
    </>
  );
}
