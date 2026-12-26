// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { RightPanel } from "@/components";
import type { AppShellState } from "../useAppShell";

export function RightPane(props: { shell: AppShellState }) {
  const { services, workspace, acquisition, tabs, progress } = props.shell;
  const { collapsed: rightCollapsed, width: rightWidth } = workspace.panels.right;
  const {
    currentViewMode, setRequestViewMode, hexMetadata, hexNavigator, selectedContainerEntry,
  } = workspace.views;
  const { viewerMetadata, linkedDataNodes } = workspace;
  const { fileManager, projectManager } = services;
  const { activeFileInfo } = progress;
  const { centerPaneTabs } = tabs;
  const { activities, activityManager } = acquisition;

  return (
    <>
      {/* Right Panel - switches based on view mode */}
      <RightPanel
        collapsed={rightCollapsed}
        width={rightWidth}
        currentViewMode={currentViewMode}
        setRequestViewMode={setRequestViewMode}
        hexMetadata={hexMetadata}
        hexNavigator={hexNavigator}
        activeFile={fileManager.activeFile}
        activeFileInfo={activeFileInfo}
        selectedEntry={selectedContainerEntry}
        viewerMetadata={viewerMetadata}
        activeTabType={centerPaneTabs.activeTabType}
        linkedDataNodes={linkedDataNodes}
        hasProject={() => !!projectManager.hasProject()}
        activities={activities}
        onCancelActivity={activityManager.cancel}
        onClearActivity={activityManager.clear}
        onPauseActivity={activityManager.pause}
        onResumeActivity={activityManager.resume}
      />
    </>
  );
}
