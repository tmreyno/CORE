// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createMemo } from "solid-js";
import { createManualSave } from "@/app/lifecycle/manualSave";
import { indexingLabel } from "@/features/search/components/IndexControls";
import { pathToBreadcrumbs } from "@/components";
import { getRecentProjects } from "@/features/settings/components/preferences";
import { getBasename } from "@/utils/pathUtils";
import { isAcquireEdition } from "@/utils/edition";
import { isTauri } from "@/utils/platform";
import type { AppServices } from "@/app/useAppServices";
import type { Workspace } from "@/app/layout/useWorkspace";
import type { AcquisitionState } from "@/app/useAcquisitionState";
import { isAcquisitionSessionPath, isCffxProjectPath } from "@/app/lifecycle/projectPaths";

export function useAppStatus({ services, workspace, acquisition }: {
  services: AppServices;
  workspace: Workspace;
  acquisition: AcquisitionState;
}) {
  const { fileManager, hashManager, searchIndex, projectManager } = services;
  const { setActivityView, showPanel } = workspace;
  const { setRequestViewMode } = workspace.views;
  const { caseDocumentsPath } = workspace.project;
  const { showWelcomeModal } = workspace.modals;
  const { activities, setAcquireExportMode, setAcquireView, setPendingExportMode } = acquisition;

  // ===========================================================================
  // Derived State & Computed Values
  // ===========================================================================

  const breadcrumbItems = () => {
    const activeFile = fileManager.activeFile();
    if (!activeFile) return [];
    return pathToBreadcrumbs(activeFile.path);
  };

  const activeFileInfo = () => {
    const active = fileManager.activeFile();
    if (!active) return undefined;
    return fileManager.fileInfoMap().get(active.path);
  };

  const openJobs = (view: "Running" | "Errors") => {
    setActivityView(view);
    showPanel("activity");
  };
  const failedActivities = createMemo(() => activities().filter(a => a.status === "failed"));
  const jobErrors = () => failedActivities().length + hashManager.verificationErrors().size + Number(!!searchIndex.indexError());

  // Activity progress items for status bar
  const activityProgressItems = (): import("@/components").ProgressItem[] => {
    const active = activities().filter(a => a.status === "running" || a.status === "pending" || a.status === "paused");
    const activityItems = active.map(activity => {
      const typeLabel = activity.type === "archive" ? "Archive" : activity.type === "triage" ? "Triage" : activity.type === "memory" ? "Memory" : activity.type === "export" ? "Export" : activity.type === "tool" ? "Tool" : "Copy";
      let detail = activity.progress?.currentFile ? getBasename(activity.progress.currentFile) : "preparing...";
      if (activity.type === "triage" && activity.progress) {
        const p = activity.progress;
        const counts = p.filesProcessed != null && p.totalFiles ? ` ${p.filesProcessed}/${p.totalFiles}` : "";
        detail = p.currentFile ? `${getBasename(p.currentFile)}${counts}` : "preparing...";
      } else if (activity.type === "memory" && activity.progress) {
        detail = activity.progress.currentFile || "preparing...";
      }
      return {
        id: activity.id,
        label: `${typeLabel}: ${detail}`,
        progress: activity.progress?.percent ?? 0,
        indeterminate: activity.status === "pending",
        onClick: () => {
          // Map activity type to export mode tab
          const targetMode: import("@/features/export/hooks/types").ExportMode =
            activity.type === "triage" ? "triage" :
            activity.type === "memory" ? "memory" : "native";

          if (isAcquireEdition()) {
            // Acquire edition: set mode + switch to export view
            setAcquireExportMode(targetMode);
            setAcquireView("export");
          } else {
            // Full edition: set pending mode + request view switch
            setPendingExportMode(targetMode);
            setRequestViewMode("export");
          }
        },
      };
    });

    // Hash batch progress items
    const batches = hashManager.activeBatches();
    const hashItems = batches.filter(b => !b.done).map(batch => ({
      id: batch.id,
      label: `${batch.stopping ? "Finishing active files · " : !batch.ready ? "Preparing · " : ""}${batch.algorithm} · ${batch.completedFiles}/${batch.totalFiles} files${batch.paused ? " · Queue paused" : ""}`,
      onClick: () => showPanel("evidence"),
      progress: batch.percent,
      indeterminate: batch.percent === 0 && !batch.paused,
      isPausable: true,
      isPaused: batch.paused,
      controlError: batch.controlError,
      onStopPending: batch.ready && !batch.stopping && batch.totalFiles > 1 ? hashManager.stopHashQueue : undefined,
      onCancel: !batch.ready || batch.stopping || batch.totalFiles <= 1 ? undefined : batch.paused
        ? () => hashManager.resumeHashQueue()
        : () => hashManager.pauseHashQueue(),
      cancelTitle: batch.paused ? "Resume hash queue" : "Pause hash queue",
    }));

    const items: import("@/components").ProgressItem[] = [...hashItems, ...activityItems];
    if (!hashItems.length) {
      for (const [path, status] of fileManager.fileStatusMap()) {
        if (status.status !== "hashing") continue;
        items.push({ id: "verify-" + path, label: "Hashing " + getBasename(path),
          progress: status.progress, indeterminate: !status.progress, onClick: () => showPanel("evidence") });
      }
    }
    if (searchIndex.indexing()) {
      const progress = searchIndex.indexProgress();
      items.unshift({
        id: "search-index",
        label: searchIndex.stopping() ? "Stopping indexing…" :
          (searchIndex.paused() ? "Paused · " : "") + indexingLabel(progress),
        progress: progress?.percent ?? 0,
        indeterminate: !progress?.filesTotal || progress.phase === "done",
        onClick: () => openJobs("Running"),
      });
    }
    return items;
  };

  // Stable case documents path - only changes when explicit case documents path changes
  // Don't use activeFile here to avoid loops when selecting documents
  const stableCaseDocsPath = createMemo(() => {
    const locations = projectManager.projectLocations();
    return caseDocumentsPath() ||
           locations?.case_documents_path ||
           locations?.evidence_path ||
           null;
  });

  // Autosave status for StatusBar indicator
  const manualSave = createManualSave();
  const autoSaveStatus = createMemo((): import("@/features/workspace/components/StatusBar").AutoSaveStatus => {
    if (manualSave.pending()) return "saving";
    if (projectManager.modified()) return "modified";
    if (projectManager.lastAutoSave()) return "saved";
    return "idle";
  });

  // Recent projects for welcome modal (convert to RecentProjectInfo format)
  // Coerce null → undefined for AppHeader's expected type
  const headerProjectName = createMemo(() => projectManager.projectName() ?? undefined);

  const welcomeModalRecentProjects = createMemo(() => {
    // Re-read on showWelcomeModal change to ensure freshness
    void showWelcomeModal();
    if (!isTauri) return [];
    return getRecentProjects().filter((project) =>
      isAcquireEdition()
        ? isAcquisitionSessionPath(project.path)
        : isCffxProjectPath(project.path),
    ).map(p => ({
      path: p.path,
      name: p.name,
      lastOpened: p.lastOpened,
    }));
  });

  return {
    manualSave, breadcrumbItems, welcomeModalRecentProjects,
    headerProjectName, stableCaseDocsPath, activityProgressItems, openJobs, failedActivities, jobErrors,
    activeFileInfo, autoSaveStatus,
  };
}

export type AppStatus = ReturnType<typeof useAppStatus>;
