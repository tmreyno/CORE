// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal, createEffect, on, batch } from "solid-js";
import { type ReviewWorkspace } from "@/features/projects/state/reviewWorkspace";
import { resolveEvidenceSources } from "@/features/evidence/hooks/evidenceSources";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { useProjectActions } from "@/hooks";
import { createProjectCloser } from "@/app/lifecycle/createProjectCloser";
import type { DiscoveredFile } from "@/types";
import { announce } from "@/utils/accessibility";
import { getBasename } from "@/utils/pathUtils";
import { isAcquireEdition } from "@/utils/edition";
import { isTauri } from "@/utils/platform";
import type { ReviewTabs } from "@/app/navigation/useReviewTabs";
import type { Workspace } from "@/app/layout/useWorkspace";
import type { AppServices } from "@/app/useAppServices";
import type { ProjectCloseModal } from "@/app/lifecycle/useProjectCloseModal";
import type { ViewerActions } from "@/app/navigation/useViewerActions";
import type { AcquisitionState } from "@/app/useAcquisitionState";
import { isAcquisitionSessionPath, isCffxProjectPath } from "@/app/lifecycle/projectPaths";
import type { AppStatus } from "@/app/layout/useAppStatus";

export function useProjectWorkflow({ services, workspace, closeUi, acquisition, tabs, progress, viewer }: {
  tabs: ReviewTabs;
  workspace: Workspace;
  services: AppServices;
  closeUi: ProjectCloseModal;
  viewer: ViewerActions;
  acquisition: AcquisitionState;
  progress: AppStatus;
}) {
  const { centerPaneTabs, reviewModes, textPositions } = tabs;
  const {
    entryContentViewMode, openTabs, selectedContainerEntry, currentViewMode, treeExpansionState,
    setCurrentViewMode, setEntryContentViewMode, setTreeExpansionState, setSelectedContainerEntry,
    setOpenTabs,
  } = workspace.views;
  const {
    reportsVisible, overview, bookmarkNotesTab, findingsFilter, pendingOnly, getProjectSearchSnapshot,
    restoredWorkspace, lastResult, reviewedSources, viewerMemory, records, layout, presets,
    activityView, setBookmarkNotesTab, setOverview, setReportsVisible, showPanel,
  } = workspace;
  const { leftPanelMode, leftPanelTab, setLeftPanelTab } = workspace.leftPanel;
  const {
    width: leftWidth, collapsed: leftCollapsed, setWidth: setLeftWidth, setCollapsed: setLeftCollapsed,
  } = workspace.panels.left;
  const {
    width: rightWidth, collapsed: rightCollapsed, setWidth: setRightWidth,
    setCollapsed: setRightCollapsed,
  } = workspace.panels.right;
  const {
    caseDocumentsPath, caseDocuments, setCaseDocumentsPath, setCaseDocuments, setPendingProjectRoot,
  } = workspace.project;
  const { setShowProjectWizard, setShowWelcomeModal } = workspace.modals;
  const { fileManager, hashManager, projectManager, processedDbManager, toast, globalLoading } = services;
  const { setBookmarkEntry } = viewer;
  const { sessionManager, setShowAcquireSessionDialog } = acquisition;
  const { manualSave } = progress;

  // =========================================================================
  // Project Actions (extracted to useProjectActions hook)
  // =========================================================================

  function captureReview():ReviewWorkspace {
    const open = new Set(centerPaneTabs.tabs().map(tab=>tab.id));
    const modes = new Map([...reviewModes].filter(([id])=>open.has(id)));
    const active = centerPaneTabs.activeTab();
    if (active?.entry || active?.documentEntry) modes.set(active.id,entryContentViewMode());
    return {
      version:1, center:reportsVisible() ? "reports" : overview() ? "dashboard" : "viewer", panelMode:leftPanelMode(),findingsTab:bookmarkNotesTab(),
      findingsFilter:findingsFilter(), pendingOnly:pendingOnly(),
      modes:[...modes],positions:[...textPositions].slice(-100),
      search:getProjectSearchSnapshot() ?? restoredWorkspace()?.search, lastResult:lastResult(),
      integrity: workspace.integrity.snapshot(),
      reviewedSources:[...reviewedSources()],
      viewerPositions:viewerMemory.snapshot(),fileReviews:[...records().values()],
      layout:layout(),presets:presets(),timeline:activityView()!=="History",
    };
  }
  const projectActions = useProjectActions({
    reviewWorkspace: captureReview,
    fileManager,
    hashManager,
    projectManager,
    processedDbManager,
    centerPaneTabs,
    toast,
    openTabs,
    selectedContainerEntry,
    leftWidth,
    rightWidth,
    leftCollapsed,
    rightCollapsed,
    leftPanelTab,
    currentViewMode,
    entryContentViewMode,
    caseDocumentsPath,
    treeExpansionState,
    caseDocuments,
    setLeftWidth,
    setRightWidth,
    setLeftCollapsed,
    setRightCollapsed,
    setLeftPanelTab,
    setCurrentViewMode,
    setEntryContentViewMode,
    setCaseDocumentsPath,
    setTreeExpansionState,
    setSelectedContainerEntry,
    setOpenTabs,
    setCaseDocuments,
    setPendingProjectRoot,
    setShowProjectWizard,
  });

  // Destructure for convenience
  const { getSaveOptions, handleSaveProject: _handleSaveProject, handleSaveProjectAs: _handleSaveProjectAs, handleLoadProject: _handleLoadProject, handleOpenDirectory, handleProjectSetupComplete: _handleProjectSetupComplete } = projectActions;

  const closeCurrentProject = createProjectCloser({
    projectManager, closeUi, getSaveOptions, toast,
    returnToDashboard: () => {
      // The home view already offers recent projects. A delayed welcome
      // overlay could intercept the first selection after closing a project.
      batch(() => {
        setShowWelcomeModal(false);
        setLeftPanelTab("dashboard");
        setOverview(false);
        setReportsVisible(false);
      });
    },
    releaseWorkspace: () => {
      batch(() => {
        centerPaneTabs.closeAllTabs();
        centerPaneTabs.clearRecentlyClosed();
        setOpenTabs([]);
        fileManager.clearAll();
        hashManager.clearAll();
        processedDbManager.clearAll();
        setCaseDocumentsPath(null);
        setCaseDocuments(null);
        setTreeExpansionState(null);
        setSelectedContainerEntry(null);
        setEntryContentViewMode("auto");
        setCurrentViewMode("info");
        setBookmarkNotesTab("bookmarks");
        setBookmarkEntry(undefined);
      });
    },
  });

  // Loading-wrapped versions of slow project operations
  let projectLoadInProgress = false;
  let projectSetupInProgress = false;
  const projectActionBusy = () => projectLoadInProgress || projectSetupInProgress;
  const reviewChanged = () => {
    if (!projectActionBusy() && projectManager.hasProject() && !projectManager.modified()) projectManager.markModified();
  };
  createEffect(on([fileManager.selectedFiles,fileManager.typeFilter,centerPaneTabs.activeTabId,treeExpansionState,
    leftPanelTab,layout,presets,overview,reportsVisible,activityView,entryContentViewMode,findingsFilter,pendingOnly,reviewedSources,bookmarkNotesTab,leftPanelMode,
    leftWidth,rightWidth,leftCollapsed,rightCollapsed,lastResult],reviewChanged,{defer:true}));
  const notifyProjectActionBusy = () => {
    toast.info(
      "Project Action In Progress",
      "Finish or cancel the current project action before starting another.",
    );
  };

  const handleLoadProject = async (path?: string) => {
    if (projectActionBusy()) {
      notifyProjectActionBusy();
      return;
    }
    const restoreCenter = () => {
      if (!projectManager.hasProject()) return;
      const saved = restoredWorkspace();
      const active = centerPaneTabs.activeTab();
      const mode = active && reviewModes.get(active.id);
      if (mode && (active.entry || active.documentEntry)) setEntryContentViewMode(mode);
      // Tab restoration runs before this point and would otherwise dismiss these views.
      setOverview(saved?.center === "dashboard");
      setReportsVisible(saved?.center === "reports");
    };
    projectLoadInProgress = true;
    try {
      if (!path) {
        if (!projectManager.hasProject() || !isTauri) {
          await _handleLoadProject();
          restoreCenter();
          return;
        }

        const selected = await open({
          filters: [{ name: "CORE-FFX Project", extensions: ["cffx"] }],
          title: "Open Project",
          multiple: false,
        });

        if (!selected) {
          return;
        }

        path = selected as string;
      }

      const canProceed = await closeCurrentProject("switch-project");
      if (!canProceed) return;
      await globalLoading.run("Loading project…", () => _handleLoadProject(path));
      restoreCenter();
    } finally {
      projectLoadInProgress = false;
    }
  };
  const handleOpenRecentProject = async (path: string) => {
    if (isAcquireEdition()) {
      if (!sessionManager) return;
      if (!isAcquisitionSessionPath(path)) {
        toast.error("Cannot Open Recent Item", "Acquire can only open .acquisition.json session files.");
        return;
      }
      try {
        await sessionManager.load(path);
        toast.success("Session Loaded", `Loaded ${getBasename(path)}`);
      } catch (e) {
        toast.error("Failed to Load Session", String(e));
      }
      return;
    }

    if (!isCffxProjectPath(path)) {
      toast.error("Cannot Open Recent Item", "Full Suite can only open .cffx project files.");
      return;
    }
    await handleLoadProject(path);
  };
  const handleSaveProject = () =>
    manualSave.run(() => globalLoading.run("Saving project…", _handleSaveProject));
  const handleSaveProjectAs = () =>
    manualSave.run(() => globalLoading.run("Saving project…", _handleSaveProjectAs));

  const [pendingSources, setPendingSources] = createSignal<DiscoveredFile[]>([]);
  const [docsVersion, refreshDocs] = createSignal(1);
  const addSources = async (paths: string[]) => {
    const id = projectManager.project()?.project_id;
    try {
      const files = await globalLoading.run("Checking evidence sources…", () => resolveEvidenceSources(paths));
      if (!files) return;
      if (!files.length) return toast.info("No supported evidence found");
      const existing = new Set(fileManager.discoveredFiles().map(file => file.path));
      const additions = files.filter(file => !existing.has(file.path));
      if (!additions.length) return toast.info("These images are already in the project");
      if (!await ask(`${id ? "Add to this project" : "Create a project with these additional sources"}?\n${additions.length} new images. Folders include subfolders.\n\n${paths.join("\n")}\n\n${additions.slice(0, 6).map(file => file.path).join("\n")}${additions.length > 6 ? "\n…" : ""}`, { title: "Review evidence sources" })) return;
      if (id !== projectManager.project()?.project_id) return toast.info("Project changed. Select the sources again.");
      if (!id) {
        setPendingSources(additions);
        setPendingProjectRoot(null);
        setShowProjectWizard(true);
        return;
      }
      fileManager.addEvidenceBatch(additions);
      projectManager.markModified();
      showPanel("evidence");
      announce("Evidence added");
      toast.success("Evidence added", String(additions.length) + " new images");
    } catch (error) { toast.error("Could not add evidence", String(error)); }
  };
  const browseSources = async (directory: boolean) => {
    if (!isTauri) return toast.info("Open the desktop app to add evidence");
    const paths = await open({ directory, multiple: true, title: directory ? "Add evidence folders" : "Select images or first segments" });
    if (paths) await addSources(paths);
  };
  const handleProjectSetupComplete = async (locations: import("@/components").ProjectLocations) => {
    if (projectActionBusy()) {
      notifyProjectActionBusy();
      return;
    }
    if (pendingSources().length && !locations.skipEvidenceScan) locations.additionalEvidence = pendingSources();
    projectSetupInProgress = true;
    try {
      const canProceed = await closeCurrentProject("new-project");
      if (!canProceed) return;
      await globalLoading.run("Setting up project…", () => _handleProjectSetupComplete(locations));
    } finally {
      setPendingSources([]);
      projectSetupInProgress = false;
    }
  };
  const handleNewProject = () => {
    if (projectActionBusy()) {
      notifyProjectActionBusy();
      return;
    }

    if (isAcquireEdition()) {
      setShowAcquireSessionDialog(true);
      return;
    }

    if (!isTauri) {
      void handleProjectSetupComplete({
        projectName: "Browser Preview Project",
        projectRoot: "browser-preview-project",
        evidencePath: "browser-preview-project/Evidence",
        processedDbPath: "browser-preview-project/Processed",
        caseDocumentsPath: "browser-preview-project/Case.Documents",
        exportsPath: "browser-preview-project/Exports",
        discoveredEvidence: [],
        discoveredDatabases: [],
        loadStoredHashes: false,
      });
      return;
    }

    setShowProjectWizard(true);
  };
  const handleScanEvidence = () =>
    globalLoading.run("Scanning for evidence…", async () => {
      const projectId = projectManager.project()?.project_id;
      const previous = fileManager.discoveredFiles();
      const selection = new Set(fileManager.selectedFiles());
      const active = fileManager.activeFile();
      const root = fileManager.scanDir().replace(/[\\/]+$/, "");
      const external = previous.filter(file => !file.path.startsWith(root + "/") && !file.path.startsWith(root + "\\"));
      await fileManager.scanForFiles();
      if (projectId !== projectManager.project()?.project_id) return;
      fileManager.addEvidenceBatch(fileManager.statusKind() === "error" ? previous : external);
      const restored = fileManager.discoveredFiles();
      fileManager.setSelectedFiles(new Set(restored.filter(f => selection.has(f.path)).map(f => f.path)));
      fileManager.setActiveFile(restored.find(f => f.path === active?.path) ?? null);
      if (projectId === projectManager.project()?.project_id && fileManager.statusKind() !== "error") {
        hashManager.invalidateChangedImages(previous, fileManager.discoveredFiles());
      }
      if (projectId && projectId === projectManager.project()?.project_id && fileManager.statusKind() === "ok") {
        projectManager.markModified();
      }
    });
  const refreshDocuments = (path: string | null) => {
    if (!path) return toast.info("Choose a case documents folder first");
    setCaseDocumentsPath(path);
    setCaseDocuments([]);
    refreshDocs(n => n + 1);
    showPanel("casedocs");
  };

  const handleCloseProject = () => closeCurrentProject("close-project");

  return {
    reviewChanged, addSources, refreshDocuments, handleScanEvidence, getSaveOptions, handleLoadProject,
    handleNewProject, handleOpenDirectory, handleSaveProject, handleSaveProjectAs, handleCloseProject,
    projectActionBusy, handleOpenRecentProject, setPendingSources, pendingSources,
    handleProjectSetupComplete, browseSources, docsVersion,
  };
}

export type ProjectWorkflow = ReturnType<typeof useProjectWorkflow>;
