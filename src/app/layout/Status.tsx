// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { StatusBar, ProgressModal } from "@/components";
import { LoadingOverlay } from "@/shared/components/ui";
import { ProjectCloseModal } from "@/features/projects/components/project/ProjectCloseModal";
import type { AppShellState } from "../useAppShell";

export function Status(props: { shell: AppShellState }) {
  const { services, workspace, closeUi, progress, projects } = props.shell;
  const { fileManager, projectManager, globalLoading } = services;
  const { activityProgressItems, autoSaveStatus } = progress;
  const { handleSaveProject } = projects;
  const { showPanel, setBookmarkNotesTab } = workspace;
  const { setShowPerformancePanel } = workspace.modals;
  const { projectCloseModal, finishProjectCloseModal } = closeUi;

  return (
    <>
      {/* Status bar */}
      <StatusBar
        statusKind={fileManager.statusKind()}
        statusMessage={fileManager.statusMessage()}
        discoveredCount={fileManager.discoveredFiles().length}
        totalSize={fileManager.totalSize()}
        selectedCount={fileManager.selectedCount()}
        systemStats={fileManager.systemStats()}
        progressItems={activityProgressItems()}
        onSaveNow={handleSaveProject}
        autoSaveStatus={projectManager.project() ? autoSaveStatus() : undefined}
        autoSaveEnabled={projectManager.autoSaveEnabled()}
        lastAutoSave={projectManager.lastAutoSave()}
        activityCount={projectManager.project()?.activity_log?.length ?? 0}
        bookmarkCount={projectManager.bookmarkCount()}
        noteCount={projectManager.noteCount()}
        onAutoSaveToggle={() => {
          const enabled = !projectManager.autoSaveEnabled();
          projectManager.setAutoSaveEnabled(enabled);
          if (enabled) {
            projectManager.startAutoSave();
          } else {
            projectManager.stopAutoSave();
          }
        }}
        onEvidenceClick={() => showPanel("evidence")}
        onBookmarkClick={() => { setBookmarkNotesTab("bookmarks"); showPanel("bookmarks"); }}
        onNoteClick={() => { setBookmarkNotesTab("notes"); showPanel("bookmarks"); }}
        onActivityClick={() => showPanel("activity")}
        onPerformanceClick={() => setShowPerformancePanel(true)}
      />

      {/* Progress Modal */}
      <ProgressModal
        show={fileManager.loadProgress().show}
        title={fileManager.loadProgress().title}
        message={fileManager.loadProgress().message}
        current={fileManager.loadProgress().current}
        total={fileManager.loadProgress().total}
        onCancel={fileManager.cancelLoading}
      />

      <ProjectCloseModal
        show={projectCloseModal().show}
        title={projectCloseModal().title}
        message={projectCloseModal().message}
        steps={projectCloseModal().steps}
        error={projectCloseModal().error}
        onDismiss={projectCloseModal().error ? finishProjectCloseModal : undefined}
      />

      {/* Global Loading Indicator */}
      <LoadingOverlay
        isLoading={globalLoading.isLoading}
        message={globalLoading.message}
        error={globalLoading.error}
        position="bottom-right"
      />
    </>
  );
}
