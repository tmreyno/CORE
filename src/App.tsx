// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal, createEffect, createMemo, on, For, Show, lazy, Suspense, batch } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { EmptyStateProjectActive } from "./components/layout/center-pane/EmptyStateProjectActive";
import { RunningJobs } from "./components/activity/RunningJobs";
import { SourceReview } from "./components/project-dashboard/SourceReview";
import { readWorkspace, TextPositions, sourceKey, type SearchResume, type ReviewWorkspace } from "./hooks/project/reviewWorkspace";
import { ExaminationView } from "./components/examination/ExaminationView";
import { evidenceEvents, savedFocus } from "./components/examination/navigation";
import { timelineInstant } from "./utils/timelineOrder";
import type { ExaminationFinding } from "./components/examination/types";
import { CoverageDashboard } from "./components/project-dashboard/CoverageDashboard";
import { createIntegrityReview, IntegrityContext } from "./components/integrity/integrity";
import { ProjectHealth } from "./components/project-dashboard/ProjectHealth";
import { IndexControls, indexingLabel } from "./components/search/IndexControls";
import { useEvidenceAvailability } from "./hooks/useEvidenceAvailability";
import { ReportHistory } from "./components/report/ReportHistory";
import { searchEntry } from "./hooks/useAppActions";
import { resolveEvidenceSources } from "./hooks/evidenceSources";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { useFileManager, useHashManager, useDatabase, useProject, useProcessedDatabases, useHistoryContext, usePreferenceEffects, useKeyboardHandler, createSearchHandlers, createContextMenuBuilders, createCommandPaletteActions, useAppState, useDatabaseEffects, useCenterPaneTabs, useActivityManager, useEntryNavigation, useActivityLogging, useProjectActions, useMenuActions, useLoadingState, useSearchIndex, useWorkspaceMode, TAB_MODULE_MAP, type DetailViewType } from "./hooks";
import { useAppLifecycle } from "./hooks/useAppLifecycle";
import { useAppHandlers } from "./hooks/useAppHandlers";
import { confirmUnsavedChanges } from "./hooks/useCloseConfirmation";
import { useDualPanelResize } from "./hooks/usePanelResize";
import { Toolbar, StatusBar, DetailPanel, ProgressModal, ContainerEntryViewer, useToast, pathToBreadcrumbs, createContextMenu, useTour, DEFAULT_TOUR_STEPS, useDragDrop, Sidebar, AppModals, RightPanel, CenterPane, LeftPanelContent, ExportPanel } from "./components";
import { LoadingOverlay } from "./components/ui";
import { AppSecondaryModals } from "./components/layout/AppSecondaryModals";
import { HelpPanel } from "./components/HelpPanel";
import { QuickActionsBar } from "./components/QuickActionsBar";
import { AppHeader } from "./components/layout/AppHeader";
import { useWorkspaceProfiles } from "./hooks/useWorkspaceProfiles";
import type { DiscoveredFile } from "./types";
import type { ViewerMetadata } from "./types/viewerMetadata";
import { ViewerContext,ViewerMemory } from "./components/investigation/viewerMemory";
import { FileReview,Resume,Timeline,timelineEntry,restoreFiles,fileKey,layouts,layoutDefaults,ReviewDecision,eventGroup,type ReviewFile,type Layout,type SavedLayout,type Verdict } from "./components/investigation/Workspace";
import { entryTarget, integrityTarget, resolveEntry, resolveIntegrityTarget } from "./components/bookmarks/entryTarget";
import { BookmarkEditDialog } from "./components/bookmarks/BookmarkEditDialog";
import type { SelectedEntry } from "./components/EvidenceTree";
import { createPreferences, getPreference, getRecentProjects } from "./components/preferences";
import { createThemeActions } from "./hooks/useTheme";
import { announce } from "./utils/accessibility";
import { logger } from "./utils/logger";
import { getBasename, getDirname } from "./utils/pathUtils";
import { isAcquireEdition, isFullEdition } from "./utils/edition";
import { isTauri } from "./utils/platform";
import { zoomIn, zoomOut, zoomReset, restoreZoom } from "./utils/zoom";
import type { AcquireView } from "./components/acquire/AcquireLayout";
import AcquireLayout from "./components/acquire/AcquireLayout";
import { getContainerType } from "./constants/ui";
import { usePortableMode } from "./hooks/usePortableMode";
import { useAcquisitionSession } from "./hooks/acquire/useAcquisitionSession";
import type { AcquisitionSessionWriter } from "./hooks/acquire/useAcquisitionRunner";
import StartSessionDialog from "./components/acquire/StartSessionDialog";
import { ProjectCloseModal, type ProjectCloseModalStep, type ProjectCloseModalStepStatus } from "./components/project/ProjectCloseModal";
import "./App.css";

// Dev-only: Performance test runner (available in console as window.__runPerfTests)
if (import.meta.env.DEV) {
  import("./utils/perfTestRunner");
}

const log = logger.scope("App");

// ============================================================================
// Lazy-loaded Components (Code Splitting)
// These are heavy components that aren't needed on initial render
// ============================================================================
const ProcessedDetailPanel = lazy(() => import("./components/ProcessedDetailPanel").then(m => ({ default: m.ProcessedDetailPanel })));
const EvidenceCollectionPanel = lazy(() => import("./components/EvidenceCollectionPanel").then(m => ({ default: m.EvidenceCollectionPanel })));
const EvidenceCollectionListPanel = lazy(() => import("./components/EvidenceCollectionListPanel").then(m => ({ default: m.EvidenceCollectionListPanel })));

type CloseWorkflowReason = "close-project" | "switch-project" | "new-project" | "window-close";
type ProjectCloseUiStepId =
  | "save-project"
  | "end-session"
  | "flush-db-sync"
  | "checkpoint-db"
  | "close-db"
  | "clear-state";

interface ProjectCloseModalState {
  show: boolean;
  title: string;
  message: string;
  error: string | null;
  steps: ProjectCloseModalStep[];
}

const isCffxProjectPath = (path: string) => path.toLowerCase().endsWith(".cffx");
const isAcquisitionSessionPath = (path: string) => path.toLowerCase().endsWith(".acquisition.json");

// AcquireLayout is eagerly imported (not lazy) because it is the primary view
// in the Acquire edition and is always needed on initial render. Lazy-loading it
// caused a visible "Loading…" flash in production builds.

function App() {
  const t0 = performance.now();
  log.info(`App component initializing (edition: ${isAcquireEdition() ? "Acquire" : "Full"})`);
  
  // ===========================================================================
  // Core Services & Hooks
  // ===========================================================================
  const toast = useToast();
  const history = useHistoryContext();
  const preferences = createPreferences();
  log.debug(`Core providers ready: toast, history, preferences (+${(performance.now() - t0).toFixed(1)}ms)`);
  
  const db = useDatabase();
  const fileManager = useFileManager();
  const hashManager = useHashManager(fileManager, () => {
    if (projectManager.hasProject()) projectManager.markModified();
  });
  log.debug(`Data hooks ready: db, fileManager, hashManager (+${(performance.now() - t0).toFixed(1)}ms)`);
  
  const projectManager = useProject();
  const processedDbManager = useProcessedDatabases();
  const workspaceProfiles = useWorkspaceProfiles();
  const workspaceMode = useWorkspaceMode();
  const globalLoading = useLoadingState();
  log.debug(`Project hooks ready: projectManager, processedDbManager, workspaceProfiles, workspaceMode, globalLoading (+${(performance.now() - t0).toFixed(1)}ms)`);
  
  // Search index lifecycle (Tantivy full-text search)
  const searchIndex = useSearchIndex({
    hasProject: () => !!projectManager.hasProject(),
    projectPath: () => projectManager.projectPath(),
    projectId: () => projectManager.project()?.project_id,
    discoveredFilePaths: () => fileManager.discoveredFiles().map(f => f.path),
    scanningEvidence: fileManager.scanningEvidence,
    scanSucceeded: () => fileManager.statusKind() === "ok",
  });
  log.debug(`Search index hook initialized (+${(performance.now() - t0).toFixed(1)}ms)`);
  
  // Theme actions (uses preferences as single source of truth)
  const themeActions = createThemeActions(
    () => preferences.preferences().theme,
    (theme) => preferences.updatePreference("theme", theme)
  );
  
  // Apply preferences to UI (font size, etc.)
  usePreferenceEffects(preferences.preferences);
  log.debug(`Theme & preference effects applied (+${(performance.now() - t0).toFixed(1)}ms)`);

  // Restore zoom level from localStorage
  restoreZoom();
  
  // ===========================================================================
  // UI State - Panels & Layout
  // ===========================================================================
  const panels = useDualPanelResize({
    left: { initialWidth: 344, minWidth: 292, maxWidth: 600, startCollapsed: false },
    right: { initialWidth: 320, minWidth: 150, maxWidth: 500, startCollapsed: false },
  });
  // Panel aliases for cleaner template usage
  const { width: leftWidth, collapsed: leftCollapsed, setWidth: setLeftWidth, setCollapsed: setLeftCollapsed } = panels.left;
  const { width: rightWidth, collapsed: rightCollapsed, setWidth: setRightWidth, setCollapsed: setRightCollapsed } = panels.right;
  
  // ===========================================================================
  // UI State - consolidated from useAppState hook
  // ===========================================================================
  const appState = useAppState();
  const { modals, views, project, leftPanel } = appState;
  log.debug(`UI state & panels initialized (+${(performance.now() - t0).toFixed(1)}ms)`);
  
  // Destructure for easier access
  const { showCommandPalette, setShowCommandPalette, showShortcutsModal, setShowShortcutsModal, 
          showPerformancePanel, setShowPerformancePanel, showSettingsPanel, setShowSettingsPanel,
          showSearchPanel, setShowSearchPanel, showWelcomeModal, setShowWelcomeModal,
          showReportWizard, setShowReportWizard, showProjectWizard, setShowProjectWizard,
          showUpdateModal, setShowUpdateModal, showMergeWizard, setShowMergeWizard,
          showImportWizard, setShowImportWizard,
          showDedupPanel, setShowDedupPanel,
          showRecoveryModal, setShowRecoveryModal,
          showUserConfirmModal, setShowUserConfirmModal,
          userConfirmAction, setUserConfirmAction,
          userConfirmProjectName, setUserConfirmProjectName } = modals;
  
  const { openTabs, setOpenTabs, currentViewMode, setCurrentViewMode, hexMetadata, setHexMetadata,
          selectedContainerEntry, setSelectedContainerEntry, entryContentViewMode, setEntryContentViewMode,
          requestViewMode, setRequestViewMode, hexNavigator, setHexNavigator, 
          treeExpansionState, setTreeExpansionState } = views;
  
  const { pendingProjectRoot, setPendingProjectRoot, caseDocumentsPath, setCaseDocumentsPath,
          caseDocuments, setCaseDocuments } = project;
  
  const { leftPanelTab, setLeftPanelTab, leftPanelMode, setLeftPanelMode } = leftPanel;
  const [bookmarkNotesTab, setBookmarkNotesTab] = createSignal<"all" | "bookmarks" | "notes">("all");
  const [selectedFindings,setSelectedFindings] = createSignal<import("./components/report/types").Finding[]>();
  const [revision, setRevision] = createSignal<import("./components/report/wizard/revision").Revision>();
  const [issued, setIssued] = createSignal<import("./types/project").ProjectReportRecord>();
  const [evidenceEventRequest, requestEvidenceEvents] = createSignal(0);
  const [activityView, setActivityView] = createSignal<"Timeline" | "History" | "Running" | "Errors">("Timeline");
  const [searchInitialSource, setSearchInitialSource] = createSignal<string>();
  type Focus = ReturnType<typeof savedFocus>;
  const [inspection, setInspection] = createSignal<{ key: string; focus: Focus }>();
  let pendingSearch: Focus | undefined;
  const [lastResult, setLastResult] = createSignal("");
  const [overview, setOverview] = createSignal(false);
  const [reportsVisible, setReportsVisible] = createSignal(false);
  // Save and activity updates replace the project object. Only a change of case
  // should discard navigation, report state and the return link to search.
  const caseIdentity = createMemo(() => projectManager.project()?.project_id);
  // Copies can share an ID. A reopened case also gets a fresh session.
  const workspaceOwner = createMemo(() => JSON.stringify([
    caseIdentity(), projectManager.projectPath(), projectManager.currentSessionId()
  ]));
  const restoredWorkspace = createMemo(on(workspaceOwner, () => readWorkspace(projectManager.project()?.ui_state)));
  const [findingsFilter,setFindingsFilter] = createSignal("");
  const [pendingOnly,setPendingOnly] = createSignal(false);
  const [reviewedSources,setReviewedSources] = createSignal(new Set<string>());
  const viewerMemory = new ViewerMemory(()=>reviewChanged());
  const [records,setRecords]=createSignal(new Map<string,ReviewFile>());
  const [layout,setLayout]=createSignal<Layout>();
  const [presets,setPresets]=createSignal<Partial<Record<Layout,SavedLayout>>>({});
  let captureSearch: (()=>SearchResume) | undefined;
  let searchOwner: string | undefined;
  const availability = useEvidenceAvailability(caseIdentity, fileManager.discoveredFiles, fileManager.scanningEvidence);
  // A completed check may land after the save snapshot was captured.
  // Carry the dirty flag through that save only for the same project session.
  let integrityEditDuringSave: string | undefined;
  const integrityChanged = () => {
    if (projectManager.loading()) integrityEditDuringSave = workspaceOwner();
    else reviewChanged();
  };
  createEffect(on(projectManager.loading, loading => {
    if (loading || !integrityEditDuringSave) return;
    if (integrityEditDuringSave === workspaceOwner()) projectManager.markModified();
    integrityEditDuringSave = undefined;
  }));
  const integrity = createIntegrityReview({
    files: fileManager.discoveredFiles,
    changed: integrityChanged,
    blocked: () => fileManager.busy() || fileManager.scanningEvidence() || searchIndex.indexing()
      || Array.from(fileManager.fileStatusMap().values()).some(s=>s.status==="hashing"),
    invalidate: path => {
      if (!hashManager.fileHashMap().has(path)) return;
      const hashes = new Map(hashManager.fileHashMap());
      hashes.delete(path);
      hashManager.setFileHashMap(hashes);
      integrityChanged();
    },
    audit: (path, description) => projectManager.logActivity("file", "integrity", description, path),
  });
  createEffect(on(workspaceOwner, () => {
    setReportsVisible(false);
    setOverview(false);
    setShowReportWizard(false);
    setRevision(undefined);
    setIssued(undefined);
    setSelectedFindings(undefined);
    const saved = restoredWorkspace();
    integrity.restore(saved?.integrity);
    setBookmarkNotesTab(saved?.findingsTab ?? "all");
    setFindingsFilter(saved?.findingsFilter ?? "");
    setPendingOnly(saved?.pendingOnly ?? false);
    setReviewedSources(new Set(saved?.reviewedSources));
    setLeftPanelMode(saved?.panelMode ?? "tabs");
    setLastResult(saved?.lastResult ?? "");
    setInspection(undefined);
    setSearchInitialSource(undefined);
    setSearchInitialQuery(undefined);
    setShowSearchPanel(false);
    setActivityView(saved?.timeline===false?"History":"Timeline");
    viewerMemory.restore(saved?.viewerPositions);
    setRecords(restoreFiles(saved?.fileReviews));
    setLayout(saved?.layout && layouts.includes(saved.layout)?saved.layout:undefined);
    setPresets(saved?.presets??{});
  }));
  const showPanel = (tab: import("./components/layout/Sidebar").LeftPanelTab) => {
    setLeftCollapsed(false);
    setReportsVisible(false);
    setOverview(tab === "dashboard");
    setLeftPanelTab(tab);
  };
  
  // Viewer metadata for right panel (emitted by ContainerEntryViewer)
  const [viewerMetadata, setViewerMetadata] = createSignal<ViewerMetadata | null>(null);
  
  // Linked data nodes for right panel (emitted by EvidenceCollectionPanel)
  const [linkedDataNodes, setLinkedDataNodes] = createSignal<import("./components/LinkedDataTree").LinkedDataNode[]>([]);
  
  // Report wizard: optional pre-selected report type from sidebar context menu
  const [initialReportType, setInitialReportType] = createSignal<import("./components/report/types").ReportType | undefined>(undefined);
  
  // Search: initial query from text selection in viewers
  const [searchInitialQuery, setSearchInitialQuery] = createSignal<string | undefined>(undefined);

  const buildProjectCloseSteps = (includeSaveStep: boolean): ProjectCloseModalStep[] => {
    const steps: ProjectCloseModalStep[] = [];

    if (includeSaveStep) {
      steps.push({
        id: "save-project",
        label: "Save project file",
        detail: "Writing the latest .cffx project snapshot to disk.",
        status: "pending",
      });
    }

    return steps.concat([
      {
        id: "end-session",
        label: "Finalize session",
        detail: "Closing the active session and capturing the final activity state.",
        status: "pending",
      },
      {
        id: "flush-db-sync",
        label: "Drain database writes",
        detail: "Waiting for queued .ffxdb writes to finish.",
        status: "pending",
      },
      {
        id: "checkpoint-db",
        label: "Checkpoint project database",
        detail: "Folding WAL data back into the main .ffxdb file.",
        status: "pending",
      },
      {
        id: "close-db",
        label: "Close project database",
        detail: "Closing the project database connection for this window.",
        status: "pending",
      },
      {
        id: "clear-state",
        label: "Clear project state",
        detail: "Resetting project-specific UI and in-memory state.",
        status: "pending",
      },
    ]);
  };

  const [projectCloseModal, setProjectCloseModal] = createSignal<ProjectCloseModalState>({
    show: false,
    title: "",
    message: "",
    error: null,
    steps: [],
  });

  const updateProjectCloseStep = (
    id: ProjectCloseUiStepId,
    status: ProjectCloseModalStepStatus,
    detail?: string,
  ) => {
    setProjectCloseModal((current) => ({
      ...current,
      steps: current.steps.map((step) =>
        step.id === id
          ? {
              ...step,
              status,
              detail: detail ?? step.detail,
            }
          : step,
      ),
    }));
  };

  const startProjectCloseModal = (
    reason: CloseWorkflowReason,
    includeSaveStep: boolean,
  ) => {
    const title = reason === "window-close"
      ? "Saving Before Close"
      : reason === "switch-project"
        ? "Closing Current Project"
        : reason === "new-project"
          ? "Preparing New Project"
          : "Closing Project";

    const message = reason === "window-close"
      ? "Finalizing project state before the window closes."
      : reason === "switch-project"
        ? "Saving and closing the current project before loading the selected project."
        : reason === "new-project"
          ? "Saving and closing the current project before creating the new project."
          : "Saving and closing the current project. The steps below reflect exactly what is being finalized.";

    setProjectCloseModal({
      show: true,
      title,
      message,
      error: null,
      steps: buildProjectCloseSteps(includeSaveStep),
    });
  };

  const finishProjectCloseModal = () => {
    setProjectCloseModal({
      show: false,
      title: "",
      message: "",
      error: null,
      steps: [],
    });
  };
  
  // Acquire edition state
  const [acquireView, setAcquireView] = createSignal<AcquireView>("dashboard");
  const [acquireExportMode, setAcquireExportMode] = createSignal<import("./hooks/export/types").ExportMode>("physical");
  const portableMode = usePortableMode();

  // Acquire session — lightweight .acquisition.json file (replaces .cffx + .ffxdb in Acquire edition)
  const sessionManager = isAcquireEdition() ? useAcquisitionSession() : null;
  const [showAcquireSessionDialog, setShowAcquireSessionDialog] = createSignal(false);

  // Stable reactive accessor: true when the current edition has an active project/session.
  // Must be a createMemo (not an inline arrow) so SolidJS tracks the dependency correctly.
  const acquireHasProject = createMemo(() =>
    isAcquireEdition()
      ? !!sessionManager?.hasSession() || !!projectManager.hasProject()
      : !!projectManager.hasProject()
  );

  log.debug(`Acquire & portable mode state ready (+${(performance.now() - t0).toFixed(1)}ms)`);

  // When Acquire browse mode activates, ensure the sidebar is visible and show evidence tab
  createEffect(on(acquireView, (view) => {
    if (isAcquireEdition() && view === "browse") {
      showPanel("evidence");
    }
  }));

  // Helper: true when Acquire edition is in browse mode
  const isAcquireBrowse = () => isAcquireEdition() && acquireView() === "browse";
  
  // Pending drive sources — set by DriveSourcePanel, consumed by ExportPanel
  const [pendingDriveSources, setPendingDriveSources] = createSignal<string[]>([]);
  const [pendingExportMode, setPendingExportMode] = createSignal<import("./hooks/export/types").ExportMode | null>(null);
  const [pendingDestination, setPendingDestination] = createSignal<string>("");
  const [pendingRemoveSources, setPendingRemoveSources] = createSignal<string[]>([]);

  // Activity Tracking — lifecycle managed by useActivityManager hook
  const activityManager = useActivityManager();
  const { activities, setActivities } = activityManager;

  // Derived: active triage activity (survives view changes for TriageMode fallback)
  const activeTriageActivity = createMemo(() =>
    activities().find(a => a.type === "triage" && (a.status === "running" || a.status === "pending"))
  );
  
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

  /** Handler: drives panel requests sources be added to the export panel */
  const handleExportSources = (paths: string[], mode?: import("./hooks/export/types").ExportMode, destination?: string) => {
    batch(() => {
      if (paths.length > 0) {
        setPendingDriveSources(prev => [...prev, ...paths]);
      }
      if (mode) setPendingExportMode(mode);
      if (destination) setPendingDestination(destination);
    });
    openExportWithDrives();
  };

  /** Handler: single source added from drive panel check (auto-send) */
  const handleSourceAdd = (path: string) => {
    setPendingDriveSources(prev => [...prev, path]);
    // Auto-open export tab on first selection
    if (!centerPaneTabs.tabs().some(t => t.type === "export")) {
      openExportWithDrives();
    }
  };

  /** Handler: single source removed from drive panel uncheck (bidirectional sync) */
  const handleSourceRemove = (path: string) => {
    // Remove from pending if not yet consumed
    setPendingDriveSources(prev => prev.filter(p => p !== path));
    // Also add to removal list for already-consumed items in export panel
    setPendingRemoveSources(prev => [...prev, path]);
  };

  /** Opens the export tab and switches the left panel to the drives/sources view */
  const openGuide = () => {
    setOverview(false);
    setReportsVisible(false);
    centerPaneTabs.openHelpTab();
  };
  const openExportWithDrives = () => {
    centerPaneTabs.openExportTab();
    showPanel("drives");
  };

  /** Register acquisition output so container metadata pre-populates evidence collection forms */
  const registerAcquisitionOutput = (outputPath: string) => {
    const containerType = getContainerType(outputPath);
    if (containerType === "default") return; // not a recognized container file

    const filename = getBasename(outputPath);
    const file: DiscoveredFile = {
      path: outputPath,
      filename,
      container_type: containerType,
      size: 0,
    };
    fileManager.addDiscoveredFile(file);
    fileManager.loadFileInfo(file).catch(() => {
      // Ignore — output may not be parseable (e.g., directory path)
    });
  };

  // ===========================================================================
  // Acquire Session Helpers (lightweight .acquisition.json — Acquire edition only)
  // ===========================================================================

  /** Adapter bridging sessionManager to the AcquisitionSessionWriter interface */
  const acquireSessionWriter: AcquisitionSessionWriter | undefined = sessionManager ? {
    addAcquisition: (record) => sessionManager.addAcquisition(record),
    updateAcquisition: (id, updates) => sessionManager.updateAcquisition(id, updates),
    addActivity: (entry) => sessionManager.addActivity(entry),
  } : undefined;

  /** Create a new acquisition session from StartSessionDialog opts */
  const handleCreateSession = async (opts: import("./hooks/acquire/useAcquisitionSession").CreateSessionOpts) => {
    if (!sessionManager) return;
    try {
      await sessionManager.create(opts);
      setShowAcquireSessionDialog(false);
      toast.success("Session Created", `Case: ${opts.caseNumber}`);
    } catch (e) {
      toast.error("Failed to Create Session", String(e));
    }
  };
  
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
  const activityProgressItems = (): import("./components").ProgressItem[] => {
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
          const targetMode: import("./hooks/export/types").ExportMode =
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
    
    const items: import("./components").ProgressItem[] = [...hashItems, ...activityItems];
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
  const [manualSavePending, setManualSavePending] = createSignal(false);
  const autoSaveStatus = createMemo((): import("./components/StatusBar").AutoSaveStatus => {
    if (manualSavePending()) return "saving";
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
    onOpenEntry: entry => openReviewFile(entry, pendingSearch),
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
      search:(searchOwner === workspaceOwner() ? captureSearch?.() : undefined) ?? restoredWorkspace()?.search, lastResult:lastResult(),
      reviewedSources:[...reviewedSources()],
      integrity: integrity.snapshot(),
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

  const closeCurrentProject = async (reason: CloseWorkflowReason): Promise<boolean> => {
    if (!projectManager.hasProject()) {
      return true;
    }

    const hasUnsavedChanges = projectManager.modified();
    let shouldSave = false;

    if (hasUnsavedChanges) {
      const decision = await confirmUnsavedChanges({
        title: "Save Project Before Closing?",
        message: "The current project has unsaved changes. Save it before closing or switching projects?",
      });

      if (decision === "cancel") {
        return false;
      }

      shouldSave = decision === "save";
    }

    startProjectCloseModal(reason, hasUnsavedChanges);

    try {
      if (hasUnsavedChanges) {
        if (shouldSave) {
          updateProjectCloseStep("save-project", "running", "Saving the latest .cffx project snapshot.");

          const saveOptions = getSaveOptions();
          if (!saveOptions) {
            updateProjectCloseStep("save-project", "failed", "The current project could not be serialized for save.");
            setProjectCloseModal((current) => ({
              ...current,
              error: "Project close stopped because the current project could not be prepared for saving.",
            }));
            return false;
          }

          const saveResult = await projectManager.saveProject(
            saveOptions,
            projectManager.projectPath() || undefined,
          );

          if (!saveResult.success) {
            const saveError = saveResult.error || "Project save failed.";
            updateProjectCloseStep("save-project", "failed", saveError);
            setProjectCloseModal((current) => ({
              ...current,
              error: saveError === "Save cancelled"
                ? "Project close was cancelled because the save dialog was cancelled."
                : saveError,
            }));
            return false;
          }

          updateProjectCloseStep("save-project", "completed", `Saved to ${getBasename(saveResult.path || projectManager.projectPath() || "project.cffx")}.`);
        } else {
          updateProjectCloseStep("save-project", "skipped", "Unsaved .cffx changes were discarded before closing the project.");
        }
      }

      const closeResult = await projectManager.clearProject({
        onProgress: ({ step, status, detail }) => {
          updateProjectCloseStep(step as ProjectCloseUiStepId, status, detail);
        },
      });

      if (!closeResult.success) {
        setProjectCloseModal((current) => ({
          ...current,
          error: closeResult.error || "Project close failed.",
        }));
        return false;
      }

      // The project manager owns persistence. Release the workspace only once
      // closing succeeds so a failed or cancelled close leaves work intact.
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

      if (closeResult.flushTimedOut) {
        toast.warning(
          "Project Closed With Pending Writes",
          "Background project DB writes were still finishing when the project close completed.",
        );
      } else if (reason === "close-project") {
        toast.success("Project Closed");
      }

      finishProjectCloseModal();
      if (reason === "close-project" && isFullEdition()) {
        // Home already lists recent projects and supports opening by path.
        // A second, delayed welcome overlay can swallow the first selection.
        batch(() => {
          setShowWelcomeModal(false);
          setLeftPanelTab("dashboard");
          setOverview(false);
          setReportsVisible(false);
        });
      }
      return true;
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : String(err);
      setProjectCloseModal((current) => ({
        ...current,
        error: errorMsg,
      }));
      return false;
    }
  };
  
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
  // A native accelerator and a WebView key event can arrive for one keystroke.
  const runManualSave = async (save: () => Promise<void>) => {
    if (manualSavePending()) return;
    setManualSavePending(true);
    try {
      await globalLoading.run("Saving project…", save);
    } finally {
      setManualSavePending(false);
    }
  };
  const handleSaveProject = () => runManualSave(_handleSaveProject);
  const handleSaveProjectAs = () => runManualSave(_handleSaveProjectAs);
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
  const handleProjectSetupComplete = async (locations: import("./components").ProjectLocations) => {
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
  const changeLocation = async (role: "evidence_path" | "processed_db_path" | "case_documents_path" | "exports_path") => {
    if (!isTauri) return toast.info("Open the desktop app to change project folders");
    const projectId = projectManager.project()?.project_id;
    const path = await open({ directory: true, multiple: false, title: "Choose project folder" });
    if (!path || projectId !== projectManager.project()?.project_id) return;
    const locations = projectManager.projectLocations();
    if (!locations) return toast.info("Project locations unavailable");
    projectManager.updateLocations({ ...locations, [role]:path, auto_discovered:false, configured_at:new Date().toISOString() });
    if (role === "case_documents_path") refreshDocuments(path);
    if (role === "processed_db_path") await handleLocationSelect(path, "processed");
    if (role === "evidence_path") fileManager.setScanDir(path);
    toast.success("Project folder updated", path);
  };
  const handleCloseProject = () => closeCurrentProject("close-project");
  
  // ===========================================================================
  // App Handlers — location selection & quick actions (extracted to useAppHandlers)
  // ===========================================================================
  
  const handleBookmarkActive = () => {
    if (!projectManager.hasProject()) {
      toast.info("Open a project to save bookmarks");
      return;
    }
    const entry = activeHashEntry();
    if (!entry || entry.isDir) {
      toast.info("Open a file inside an evidence container to bookmark it");
      return;
    }
    setBookmarkEntry(entry);
  };

  const { handleLocationSelect, handleQuickAction, commands: actions } = useAppHandlers({
    onBookmarkActive: handleBookmarkActive,
    processedDbManager,
    fileManager,
    hashManager,
    projectManager,
    centerPaneTabs,
    toast,
    setLeftPanelTab: showPanel,
    setLeftCollapsed,
    handleScanEvidence,
    setShowSearchPanel,
    setShowReportWizard,
    setShowSettingsPanel,
    setShowCommandPalette,
    setShowDedupPanel,
  });
  
  // ===========================================================================
  // Entry Navigation (extracted to useEntryNavigation hook)
  // ===========================================================================
  
  const entryNav = useEntryNavigation({
    fileManager,
    centerPaneTabs,
    processedDbManager,
    setSelectedContainerEntry,
    setEntryContentViewMode,
    toast,
    logActivity: projectManager.logActivity,
  });
  
  // Context menu builders from useAppActions
  const { getFileContextMenuItems } = createContextMenuBuilders({
    fileManager,
    hashManager,
    projectManager,
    toast,
    buildSaveOptions: getSaveOptions,
    onOpenEvidenceFile: centerPaneTabs.openEvidenceFile,
  });

  const activeHashEntry = (): SelectedEntry | null => {
    const tab = centerPaneTabs.activeTab();
    if (tab?.type === "entry" && tab.entry) return tab.entry;
    if (tab?.type === "document" && tab.documentEntry) return tab.documentEntry;
    if (tab) return null;
    return selectedContainerEntry();
  };

  const parentFileForEntry = (entry: SelectedEntry): DiscoveredFile | null => {
    const active = fileManager.activeFile();
    if (active?.path === entry.containerPath || (entry.isDiskFile && active?.path === entry.entryPath)) {
      return active;
    }

    return (
      fileManager
        .discoveredFiles()
        .find((file) => file.path === entry.containerPath || (entry.isDiskFile && file.path === entry.entryPath)) ??
      null
    );
  };

  const sourcesByPath=createMemo(()=>new Map(fileManager.discoveredFiles().map(file=>[file.path,file])));
  const reviewList=createMemo(()=>{
    const sources=sourcesByPath();
    return [...records().values()].filter(r=>{
      const source=sources.get(r.entry.containerPath);
      return source && r.source===sourceKey(source);
    }).sort((a,b)=>b.at.localeCompare(a.at));
  });
  const reviewEntry=createMemo(()=>{
    const entry=centerPaneTabs.activeTab()?.entry;
    if(projectManager.hasProject() && entry && !entry.isDir && !entry.isDiskFile && sourcesByPath().has(entry.containerPath))return entry;
  });
  function assess(entry:SelectedEntry,decision?:Verdict){
    const parent=sourcesByPath().get(entry.containerPath);
    if(!parent)return;
    const key=fileKey(entry), source=sourceKey(parent);
    const previous=records().get(key);
    const status=decision??(previous?.source===source?previous.status:"Pending");
    if(!decision && previous?.source===source && reviewList()[0]===previous)return;
    const {metadata:_metadata,ntfs:_ntfs,...target}=entry;
    setRecords(prev=>new Map(prev).set(key,{entry:target,source,status,at:new Date().toISOString()}));
    if(decision)projectManager.logActivity("file","assess",decision+" · "+entry.name,entryTarget(entry).target_path,{itemAddr:entry.itemAddr});
    reviewChanged();
  }
  createEffect(on(reviewEntry,entry=>{if(entry)assess(entry);}));
  function focusFor(entry: SelectedEntry) {
    const current = inspection();
    return current?.key === fileKey(entry) ? current.focus : undefined;
  }
  function saveExamination(entry: SelectedEntry, item: ExaminationFinding, timeline = false) {
    if (!projectManager.hasProject()) return;
    const target = entryTarget(entry);
    const existing = projectManager.project()?.bookmarks?.find(bookmark => {
      const saved = bookmark.context?.entry as SelectedEntry | undefined;
      return bookmark.target_path === target.target_path && saved && fileKey(saved) === fileKey(entry)
        && savedFocus(bookmark.context).initialId === item.id;
    });
    const dated = timeline && !!item.timestamp && !!timelineInstant(item.timestamp);
    const context = {
      ...target.context,
      searchQuery: focusFor(entry)?.query,
      matchType: focusFor(entry)?.query ? "content" : undefined,
      coverage: focusFor(entry)?.coverage,
      ...existing?.context,
      examination: item,
      timeline: dated || existing?.context?.timeline === true,
    };
    if (existing) {
      if (dated && !existing.context?.timeline) projectManager.updateBookmark(existing.id, { context });
    } else {
      projectManager.addBookmark({
        target_type: "file", name: item.title, target_path: target.target_path, context,
        tags: [item.kind === "message" ? "Email" : item.kind === "page" ? "PDF page" : "Forensic artifact"],
        notes: item.description,
      });
    }
    if (dated) {
      requestEvidenceEvents(n => n + 1);
      showPanel("activity");
      setActivityView("Timeline");
      toast.success("Evidence event saved", item.title);
    } else {
      toast.success(existing ? "Already bookmarked" : "Bookmark saved", item.title);
    }
  }
  const timelineEvents = createMemo(() => [
    ...evidenceEvents(projectManager.project()?.bookmarks),
    ...(projectManager.project()?.activity_log ?? []),
  ]);
  function openReviewFile(entry:SelectedEntry, focus?: Focus){
    setInspection(focus ? {key: fileKey(entry), focus} : undefined);
    const existing=centerPaneTabs.tabs().find(t=>t.entry && fileKey(t.entry)===fileKey(entry));
    if(existing)return activateTab(existing.id);
    setReportsVisible(false);setOverview(false);
    const parent=sourcesByPath().get(entry.containerPath);
    if(parent)fileManager.setActiveFile(parent);
    entryNav.handleSelectEntry(entry);
  }
  function openIntegrityFinding(source: string, path: string) {
    integrity.navigate(true, source, path);
    showPanel("dashboard");
  }
  function openFinding(item:import("./types/project").ProjectBookmark|import("./types/project").ProjectNote){
    const issue = resolveIntegrityTarget(item, fileManager.discoveredFiles());
    if (issue) return openIntegrityFinding(issue.source, issue.path);
    const entry=resolveEntry(item,fileManager.discoveredFiles());
    showPanel("bookmarks");setBookmarkNotesTab("all");setPendingOnly(false);
    setFindingsFilter("name" in item?item.name:item.title);
    if(entry)openReviewFile(entry, savedFocus("context" in item ? item.context : undefined));
    else if(item.target_path){
      const source=sourcesByPath().get(item.target_path);
      if(source)void entryNav.handleSelectEvidenceFile(source);
    }
  }
  function eventTarget(e:import("./types/project").ActivityLogEntry):(()=>void)|undefined{
    if (e.action === "evidence_event") {
      const saved = projectManager.project()?.bookmarks.find(b => b.id === e.details?.bookmarkId);
      return saved ? () => openFinding(saved) : undefined;
    }
    const group=eventGroup(e);
    if(group==="Reports & exports" && /report/i.test(e.action+" "+e.description))return ()=>{setOverview(false);setReportsVisible(true);};
    if(group==="Findings")return ()=>{showPanel("bookmarks");setBookmarkNotesTab("all");setPendingOnly(false);setFindingsFilter(e.file_path??"");};
    if(!e.file_path)return;
    const file=e.details?.containerPath == null && sourcesByPath().get(e.file_path);
    if(file)return ()=>{showPanel("evidence");void entryNav.handleSelectEvidenceFile(file);};
    const entry=timelineEntry(e,reviewList());
    if(entry)return ()=>openReviewFile(entry);
  }
  function applyLayout(name:Layout,reset=false){
    const fallback=layoutDefaults(name);
    const value=(!reset&&presets()[name])||fallback;
    const width=(n:number,defaultWidth:number)=>Number.isFinite(n)?Math.min(Math.max(250,n),Math.max(260,Math.floor(window.innerWidth*.4))):defaultWidth;
    batch(()=>{
      setLayout(name);
      showPanel(name==="Findings"?"bookmarks":name==="Report"?"dashboard":"evidence");
      if(name==="Findings")setBookmarkNotesTab("all");
      if(name==="Report"){setOverview(false);setReportsVisible(true);}
      setLeftPanelMode(value.mode==="unified"?"unified":"tabs");
      setLeftWidth(width(value.left,fallback.left));setRightWidth(width(value.right,fallback.right));
      setLeftCollapsed(value.hideLeft===true);setRightCollapsed(value.hideRight===true);
      if(reset)setPresets(prev=>({...prev,[name]:undefined}));
    });
  }
  function saveLayout(name:Layout){
    setPresets({...presets(),[name]:{left:leftWidth(),right:rightWidth(),hideLeft:leftCollapsed(),hideRight:rightCollapsed(),mode:leftPanelMode()}});
    toast.success("Layout saved",name+" · this project");
  }

  const handleHashActive = () => {
    const entry = activeHashEntry();
    if (entry && !entry.isDir) {
      void hashManager.hashEntry(entry, parentFileForEntry(entry));
      return;
    }

    const active = fileManager.activeFile();
    if (active) void hashManager.hashSingleFile(active);
  };
  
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
  const projectActionsForHome: import("./components/layout/center-pane/types").ProjectActions = {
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

  // Database synchronization effects
  useDatabaseEffects({ db, fileManager });
  log.debug(`DB effects, keyboard, and command palette ready (+${(performance.now() - t0).toFixed(1)}ms)`);

  // ===========================================================================
  // Lifecycle — Window Title, Close Confirmation, Mount & Cleanup
  // (extracted to useAppLifecycle hook)
  // ===========================================================================
  const { isCompact } = useAppLifecycle({
    fileManager,
    projectManager,
    workspaceProfiles,
    db,
    tour,
    preferences,
    getSaveOptions,
    setShowWelcomeModal: (show) => {
      if (!show || (!showProjectWizard() && !projectActionBusy() && !projectManager.hasProject())) setShowWelcomeModal(show);
    },
  });
  log.debug(`Lifecycle hook ready (+${(performance.now() - t0).toFixed(1)}ms)`);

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
        await invoke("cleanup_preview_cache");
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
        const result = await invoke<string>("collect_support_logs", { destPath: path });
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

  // Defer portable mode check until a project is loaded
  createEffect(on(
    () => !!projectManager.hasProject(),
    (hasProject, prevHasProject) => {
      if (hasProject && !prevHasProject) {
        portableMode.check();
      }
    }
  ));

  // Auto-switch sidebar tab when the active tab's module becomes disabled
  createEffect(on(
    () => workspaceMode.enabledModules(),
    (mods) => {
      const currentTab = leftPanelTab();
      const requiredModule = TAB_MODULE_MAP[currentTab];
      // Tabs without a required module (bookmarks, search) are always valid
      if (!["dashboard", "activity", "evidence"].includes(currentTab) && requiredModule && !mods.includes(requiredModule)) {
        setLeftPanelTab(workspaceMode.getFirstEnabledTab());
      }
    }
  ));

  // Show user confirmation modal when a project is opened or created (full edition only)
  createEffect(on(
    () => !!projectManager.hasProject(),
    (hasProject, prevHasProject) => {
      // Only trigger on the transition false → true
      if (hasProject && !prevHasProject && isFullEdition()) {
        const shouldConfirm = getPreference("confirmUserOnProjectOpen");
        const profiles = preferences.preferences().userProfiles || [];
        if (shouldConfirm && profiles.length > 0) {
          setUserConfirmAction("open");
          setUserConfirmProjectName(projectManager.projectName() || "");
          setShowUserConfirmModal(true);
        }
      }
    }
  ));

  // Shared DetailPanel props builder — avoids duplicating ~25 props across tab and fallback views
  const activeCenterEvidenceFile = createMemo(() => {
    const tab = centerPaneTabs.activeTab();
    return tab?.type === "evidence" ? tab.file ?? null : null;
  });

  const sharedDetailPanelProps = (activeFile: DiscoveredFile) => ({
    activeFile,
    fileInfoMap: fileManager.fileInfoMap,
    fileStatusMap: fileManager.fileStatusMap,
    fileHashMap: hashManager.fileHashMap,
    hashHistory: hashManager.hashHistory,
    tree: fileManager.tree(),
    filteredTree: fileManager.filteredTree(),
    treeFilter: fileManager.treeFilter(),
    onTreeFilterChange: (filter: string) => fileManager.setTreeFilter(filter),
    selectedHashAlgorithm: hashManager.selectedHashAlgorithm(),
    storedHashesGetter: hashManager.getAllStoredHashesSorted,
    busy: fileManager.busy(),
    onLoadInfo: (file: DiscoveredFile) => fileManager.loadFileInfo(file, true),
    formatHashDate: hashManager.formatHashDate,
    onTabSelect: (file: DiscoveredFile | null) => file && centerPaneTabs.openEvidenceFile(file),
    onTabsChange: (tabs: import("./components").OpenTab[]) => setOpenTabs(tabs),
    onMetadataLoaded: setHexMetadata,
    onViewModeChange: setCurrentViewMode,
    onHexNavigatorReady: handleHexNavigatorReady,
    requestViewMode: requestViewMode(),
    onViewModeRequestHandled: () => setRequestViewMode(null),
    breadcrumbItems: breadcrumbItems(),
    onBreadcrumbNavigate: (path: string) => {
      log.debug(`Breadcrumb navigate to: ${path}`);
      const matchingFile = fileManager.discoveredFiles().find(f => 
        path.startsWith(f.path) || f.path.includes(path)
      );
      if (matchingFile) {
        entryNav.handleSelectEvidenceFile(matchingFile);
      }
    },
    scanDir: fileManager.scanDir(),
    selectedFiles: fileManager.discoveredFiles().filter(f => 
      fileManager.selectedFiles().has(f.path)
    ),
    onHashComputed: (entries: import("./types").HashHistoryEntry[]) => {
      hashManager.addTransferHashesToHistory(entries);
    },
  });

  return (
    <IntegrityContext.Provider value={integrity}>
    <div ref={appContainerRef} class="app-root" classList={{ 'is-resizing': panels.isDragging() }}>
      {/* Drag overlay */}
      <Show when={dragDrop.isDragging()}>
        <div class="fixed inset-0 z-[1000] bg-bg/90 flex items-center justify-center pointer-events-none">
          <div class={`p-12 rounded-2xl border-2 border-dashed transition-all ${dragDrop.isOver() ? "border-accent bg-accent/20 scale-105" : "border-border-subtle bg-bg-panel/50"}`}>
            <div class="text-6xl mb-4 text-center">📂</div>
            <div class="text-xl font-semibold text-txt text-center">
              {dragDrop.isOver() ? "Release to import" : "Drop evidence files here"}
            </div>
            <div class="text-sm text-txt-secondary text-center mt-2">
              E01, AD1, L01, Raw images, or archives
            </div>
          </div>
        </div>
      </Show>
      
      {/* Skip link for accessibility */}
      <a href="#main-content" class="skip-link">
        Skip to main content
      </a>
      
      {/* All Modals and Overlays */}
      <Show when={bookmarkEntry()} keyed>
        {(entry) => (
          <BookmarkEditDialog
            creating
            bookmark={{ id: "", created_at: "", created_by: "", target_type: "file", name: entry.name, ...entryTarget(entry) }}
            onCancel={() => setBookmarkEntry(undefined)}
            onSave={(_, updates) => {
              projectManager.addBookmark({ target_type: "file", name: entry.name, ...entryTarget(entry), ...updates });
              setBookmarkEntry(undefined);
              setBookmarkNotesTab("bookmarks");
              showPanel("bookmarks");
              toast.success("Bookmark saved", updates.name);
            }}
          />
        )}
      </Show>
      <AppModals
        commandPaletteActions={paletteDefaults().map(item => {
          const action = paletteBindings[item.id];
          return action ? { ...item, label: action.label, disabled: action.disabled(), onSelect: action.run } : item;
        })}
        showCommandPalette={showCommandPalette}
        setShowCommandPalette={setShowCommandPalette}
        showShortcutsModal={showShortcutsModal}
        setShowShortcutsModal={setShowShortcutsModal}
        showPerformancePanel={showPerformancePanel}
        setShowPerformancePanel={setShowPerformancePanel}
        showSettingsPanel={showSettingsPanel}
        setShowSettingsPanel={setShowSettingsPanel}
        preferences={preferences.preferences()}
        onUpdatePreference={(key, value) => preferences.updatePreference(key, value)}
        onUpdateShortcut={(action, shortcut) => preferences.updateShortcut(action, shortcut)}
        onResetToDefaults={preferences.resetToDefaults}
        searchIndex={searchIndex}
        resumeSearch={restoredWorkspace()?.search}
        registerSearch={getter => { searchOwner = workspaceOwner(); captureSearch = getter; }}
        onSearchChange={reason => { if (reason !== "saved") setLastResult(""); reviewChanged(); }}
        searchSessionId={projectManager.currentSessionId()}
        onSearchExport={(...args) => { projectManager.logActivity(...args); reviewChanged(); }}
        showSearchPanel={showSearchPanel}
        setShowSearchPanel={setShowSearchPanel}
        onSearch={handleSearch}
        sources={fileManager.discoveredFiles().map(f => f.path)}
        onBookmarkResults={(hits, query) => {
          let added = 0;
          for (const hit of hits) {
            const file = fileManager.discoveredFiles().find(f => f.path === (hit.containerPath || hit.path));
            if (!file || hit.isDir || hit.id.startsWith("fts:")) continue;
            const target = entryTarget(searchEntry(hit, file));
            projectManager.addBookmark({
              target_type: "file", name: hit.name, ...target,
              context: { ...target.context, searchQuery: query, coverage: hit.coverage, matchType: hit.matchType },
            });
            added++;
          }
          toast.info("Findings", `${added} of ${hits.length} results bookmarked`);
        }}
        onSelectSearchResult={hit => {
          setReportsVisible(false);
          setLastResult(hit.name);
          setOverview(false);
          if (hit.id.startsWith("fts:")) {
            const note = hit.matchType?.includes("note");
            setBookmarkNotesTab(note ? "notes" : "bookmarks");
            showPanel(note || hit.matchType?.includes("bookmark") ? "bookmarks" : "activity");
            toast.info("Project record", hit.name);
          } else {
            pendingSearch = {
              initialId: hit.pageNumber ? "page:" + hit.pageNumber : undefined,
              query: hit.matchType === "content" ? captureSearch?.().query : undefined,
              coverage: hit.coverage,
            };
            try { handleSearchResultSelect(hit); } finally { pendingSearch = undefined; }
          }
        }}
        searchInitialQuery={searchInitialQuery}
        searchInitialSource={searchInitialSource}
        onSearchInitialQueryConsumed={() => { setSearchInitialQuery(undefined); setSearchInitialSource(undefined); }}
        showDedupPanel={showDedupPanel}
        setShowDedupPanel={setShowDedupPanel}
        fileContextMenu={fileContextMenu}
        saveContextMenu={saveContextMenu}
        showWelcomeModal={showWelcomeModal}
        setShowWelcomeModal={setShowWelcomeModal}
        onNewProject={handleNewProject}
        onOpenProject={handleLoadProject}
        recentProjects={welcomeModalRecentProjects}
        onSelectRecentProject={handleOpenRecentProject}
        tour={tour}
        showProjectWizard={showProjectWizard}
        onCancelSetup={() => setPendingSources([])}
        pendingPaths={pendingSources().map(file => file.path)}
        projectKey={caseIdentity()}
        projectPath={projectManager.projectPath()}
        setShowProjectWizard={setShowProjectWizard}
        pendingProjectRoot={pendingProjectRoot}
        setPendingProjectRoot={setPendingProjectRoot}
        onProjectSetupComplete={handleProjectSetupComplete}
      />
      
      {/* Secondary Modals — UserConfirm, Report, Update, Merge, Recovery */}
      <AppSecondaryModals
        fileManager={fileManager}
        hashManager={hashManager}
        projectManager={projectManager}
        showUserConfirmModal={showUserConfirmModal}
        setShowUserConfirmModal={setShowUserConfirmModal}
        userConfirmAction={userConfirmAction}
        userConfirmProjectName={userConfirmProjectName}
        userProfiles={preferences.preferences().userProfiles || []}
        defaultUserProfileId={preferences.preferences().defaultUserProfileId || ""}
        onUpdatePreference={(key, value) => preferences.updatePreference(key, value)}
        setShowSettingsPanel={setShowSettingsPanel}
        showReportWizard={showReportWizard}
        setShowReportWizard={setShowReportWizard}
        revision={revision()}
        initialFindings={selectedFindings()}
        unavailable={availability.offline()}
        pathCheck={availability.error() || (availability.checking() || fileManager.scanningEvidence() ? "Checking evidence paths…" : undefined)}
        onResetRevision={() => {setRevision(undefined);setSelectedFindings(undefined);}}
        onIssued={record => { if (record) { setIssued(record); setReportsVisible(true); } }}
        initialReportType={initialReportType}
        setInitialReportType={setInitialReportType}
        showUpdateModal={showUpdateModal}
        setShowUpdateModal={setShowUpdateModal}
        showMergeWizard={showMergeWizard}
        setShowMergeWizard={setShowMergeWizard}
        onLoadProject={handleLoadProject}
        showImportWizard={showImportWizard}
        setShowImportWizard={setShowImportWizard}
        showRecoveryModal={showRecoveryModal}
        setShowRecoveryModal={setShowRecoveryModal}
      />

      {/* Acquire Session Dialog — lightweight session creation for Acquire edition */}
      <Show when={isAcquireEdition() && showAcquireSessionDialog()}>
        <StartSessionDialog
          isOpen={true}
          onClose={() => setShowAcquireSessionDialog(false)}
          onCreate={handleCreateSession}
          defaultExaminer={sessionManager?.examiner() || undefined}
        />
      </Show>
      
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
        isModuleEnabled={(m) => workspaceMode.isModuleEnabled(m as import("./components/preferences").FeatureModule)}
      />
      </Show>
      
      {/* Quick Actions Bar - hidden by default, toggled via title bar ⚡ button */}
      <Show when={showQuickActions() && !isAcquireEdition()}>
        <QuickActionsBar
          actions={workspaceProfiles.currentProfile()?.quick_actions}
          compact={isCompact()}
          onAction={handleQuickAction}
          isModuleEnabled={(m) => workspaceMode.isModuleEnabled(m as import("./components/preferences").FeatureModule)}
        />
      </Show>

      {/* Acquire browse mode: back to dashboard bar + panel toggles */}
      <Show when={isAcquireEdition() && acquireView() === "browse"}>
        <div class="flex items-center px-3 py-1 border-b border-border bg-bg-secondary">
          <button class="btn btn-ghost gap-1 text-xs py-1 px-2" onClick={() => setAcquireView("dashboard")}>
            ← Dashboard
          </button>
          <span class="text-xs text-txt-muted ml-2">Evidence Browser</span>

          {/* Selection summary + acquisition actions */}
          <div class="flex items-center gap-2 ml-4">
            <Show when={fileManager.selectedFiles().size > 0}>
              <span class="text-xs text-accent font-medium">
                {fileManager.selectedFiles().size} selected
              </span>
              <button
                class="btn-sm btn-primary gap-1 text-xs py-0.5 px-2"
                onClick={() => {
                  setAcquireExportMode("native");
                  setAcquireView("export");
                }}
              >
                Acquire Selected →
              </button>
              <button
                class="btn-sm btn-ghost text-xs py-0.5 px-1.5"
                onClick={() => {
                  // Deselect all
                  fileManager.discoveredFiles().forEach(f => {
                    if (fileManager.selectedFiles().has(f.path)) {
                      fileManager.toggleFileSelection(f.path);
                    }
                  });
                }}
              >
                Deselect All
              </button>
            </Show>
            <Show when={fileManager.selectedFiles().size === 0 && fileManager.discoveredFiles().length > 0}>
              <button
                class="btn-sm btn-ghost gap-1 text-xs py-0.5 px-2 text-txt-muted"
                onClick={() => fileManager.toggleSelectAll()}
              >
                Select All
              </button>
            </Show>
          </div>

          {/* Panel layout toggle — same 3-rect SVG as AppHeader */}
          <div class="ml-auto flex items-center gap-0.5">
            <div class="flex items-center justify-center p-1.5 rounded-md text-txt-muted">
              <svg class="w-7 h-4" viewBox="0 0 30 20" fill="none" xmlns="http://www.w3.org/2000/svg">
                <rect x="1" y="3" width="6" height="14" rx="1"
                  fill={leftCollapsed() ? "none" : "currentColor"}
                  stroke="currentColor" stroke-width="1.2"
                  opacity={leftCollapsed() ? "0.4" : "1"}
                  pointer-events="all"
                  class="cursor-pointer transition-all duration-150"
                  style={{ color: leftCollapsed() ? "var(--color-txt-muted)" : "var(--color-accent)" }}
                  onClick={() => setLeftCollapsed((prev) => !prev)}
                >
                  <title>{leftCollapsed() ? "Show Left Panel" : "Hide Left Panel"}</title>
                </rect>
                <rect x="9" y="3" width="12" height="14"
                  fill="currentColor"
                  stroke="currentColor" stroke-width="1.2" opacity="0.5"
                  pointer-events="all"
                  class="cursor-pointer transition-all duration-150"
                  onClick={() => {
                    const bothVisible = !leftCollapsed() && !rightCollapsed();
                    setLeftCollapsed(bothVisible);
                    setRightCollapsed(bothVisible);
                  }}
                >
                  <title>{!leftCollapsed() && !rightCollapsed() ? "Hide Both Panels" : "Show Both Panels"}</title>
                </rect>
                <rect x="23" y="3" width="6" height="14" rx="1"
                  fill={rightCollapsed() ? "none" : "currentColor"}
                  stroke="currentColor" stroke-width="1.2"
                  opacity={rightCollapsed() ? "0.4" : "1"}
                  pointer-events="all"
                  class="cursor-pointer transition-all duration-150"
                  style={{ color: rightCollapsed() ? "var(--color-txt-muted)" : "var(--color-accent)" }}
                  onClick={() => setRightCollapsed((prev) => !prev)}
                >
                  <title>{rightCollapsed() ? "Show Right Panel" : "Hide Right Panel"}</title>
                </rect>
              </svg>
            </div>
          </div>
        </div>
      </Show>

      {/* Main Content Area — Acquire edition replaces three-panel layout */}
      <Show when={!isAcquireEdition() || acquireView() === "browse"} fallback={
        <main class="app-main">
            <AcquireLayout
              onSettings={() => setShowSettingsPanel(true)}
              onHelp={openGuide}
              onCommandPalette={() => setShowCommandPalette(true)}
              onOpenProject={handleLoadProject}
              onOpenRecentProject={handleOpenRecentProject}
              onNewProject={handleNewProject}
              projectName={() => (
                isAcquireEdition()
                  ? sessionManager?.projectName() || projectManager.projectName()
                  : projectManager.projectName()
              ) || undefined}
              hasProject={acquireHasProject}
              evidenceCount={() => fileManager.discoveredFiles().length}
              initialSources={() => fileManager.discoveredFiles()
                .filter(f => fileManager.selectedFiles().has(f.path))
                .map(f => f.path)
              }
              initialExaminerName={() => (
                isAcquireEdition()
                  ? sessionManager?.examiner()
                      || projectManager.project()?.owner_name
                      || projectManager.project()?.current_user
                  : projectManager.project()?.owner_name || projectManager.project()?.current_user
              ) || undefined}
              onExportComplete={(outputPath) => {
                toast.success("Export Complete", `Files exported to: ${outputPath}`);
                registerAcquisitionOutput(outputPath);
              }}
              initialDestination={
                isAcquireEdition()
                  ? sessionManager?.outputFolder() || projectManager.projectLocations()?.exports_path || ""
                  : projectManager.projectLocations()?.exports_path || ""
              }
              onActivityCreate={(activity) => {
                setActivities(list => [...list, activity]);
              }}
              onActivityUpdate={(id, updates) => {
                setActivities(list =>
                  list.map(a => a.id === id ? { ...a, ...updates } : a)
                );
              }}
              caseNumber={() => (
                isAcquireEdition()
                  ? sessionManager?.caseNumber() || projectManager.caseNumber()
                  : projectManager.caseNumber()
              ) || undefined}
              discoveredFiles={fileManager.discoveredFiles}
              fileInfoMap={fileManager.fileInfoMap}
              onVerifyHashes={() => {
                hashManager.hashAllFiles();
              }}
              acquireView={acquireView}
              setAcquireView={setAcquireView}
              initialExportMode={acquireExportMode}
              setInitialExportMode={setAcquireExportMode}
              isPortable={portableMode.isPortable}
              portableConfig={portableMode.config}
              activeTriageActivity={activeTriageActivity}
              evidenceBasePath={
                isAcquireEdition()
                  ? sessionManager?.evidenceFolder() || projectManager.projectLocations()?.evidence_path || ""
                  : projectManager.projectLocations()?.evidence_path || ""
              }
              currentUsername={
                isAcquireEdition()
                  ? sessionManager?.examiner() || projectManager.project()?.current_user || undefined
                  : projectManager.project()?.current_user || undefined
              }
              sessionWriter={acquireSessionWriter}
            />
        </main>
      }>
      <main class="app-main">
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
          onReportType={(type: string) => { if (projectManager.hasProject()) { setInitialReportType(type as import("./components/report/types").ReportType); setShowReportWizard(true); } }}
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
              await invoke("write_text_file", { path, content });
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
        <Show when={!leftCollapsed()}>
          <aside class="left-panel" style={{ width: `${isAcquireBrowse() ? leftWidth() : leftWidth() - 72}px` }}>
            {/* Panel Content Area — extracted to LeftPanelContent component */}
            <Show when={leftPanelTab() === "dashboard" && projectManager.hasProject()}>
              <div class="p-2 flex gap-2 flex-wrap text-xs border-b border-border max-h-[40%] overflow-auto">
                <button class="text-accent" onClick={handleSaveProject}>Save</button>
                <button class="text-accent" onClick={handleSaveProjectAs}>Save as…</button>
                <button class="text-accent" onClick={() => setShowRecoveryModal(true)}>Recovery</button>
                <button class="text-accent" onClick={() => setShowMergeWizard(true)}>Merge projects</button>
                <button class="text-accent" onClick={() => setShowSettingsPanel(true)}>Settings</button>
                <details class="w-full">
                  <summary class="text-accent cursor-pointer">Project folders</summary>
                  <div class="max-h-48 overflow-auto space-y-1">
                    <For each={["evidence_path","processed_db_path","case_documents_path","exports_path"] as const}>{role =>
                      <button class="block text-left break-all hover:underline" onClick={() => changeLocation(role)}>
                        <strong>{{evidence_path:"Evidence scan",processed_db_path:"Databases",case_documents_path:"Case documents",exports_path:"Exports"}[role]}</strong>
                        <br/>{projectManager.projectLocations()?.[role] || "Choose folder…"}
                      </button>
                    }</For>
                  </div>
                </details>
                <Show when={centerPaneTabs.activeTab()}>{tab =>
                  <button class="w-full text-left truncate" onClick={() => showPanel("evidence")}>Resume · {tab().title}</button>
                }</Show>
              </div>
            </Show>
            <Show when={leftPanelTab() === "activity"}>
              <div class="p-2 flex flex-wrap gap-1 text-xs border-b border-border">
                <For each={["Timeline","History","Running","Errors"] as const}>{view =>
                  <button class="btn btn-sm" classList={{"text-accent":activityView() === view}} aria-pressed={activityView() === view} onClick={() => setActivityView(view)}>{view}</button>
                }</For>
              </div>
              <Show when={activityView()==="Timeline"}>
                <Timeline evidenceRequest={evidenceEventRequest()} onRequestHandled={() => requestEvidenceEvents(0)} events={timelineEvents()} canOpen={e=>!!eventTarget(e)} open={e=>eventTarget(e)?.()} />
              </Show>
              <Show when={activityView() === "Running"}>
                <RunningJobs jobs={activityProgressItems()} index={searchIndex} />
              </Show>
              <Show when={activityView() === "Errors"}>
                <div class="p-3 text-xs overflow-auto break-words space-y-3">
                  <Show when={searchIndex.indexError()}>
                    <section class="space-y-2">
                      <h3 class="font-semibold">Search index</h3>
                      <p class="text-warning">{searchIndex.indexError()}</p>
                      <IndexControls index={searchIndex} onRetry={() => openJobs("Running")} />
                    </section>
                  </Show>
                  <For each={failedActivities()}>{job => <p class="break-all">{job.destination} — {job.error}</p>}</For>
                  <For each={[...hashManager.verificationErrors()]}>{([path, issue]) =>
                    <section class="space-y-1">
                      <p class="break-all"><strong>{getBasename(path)}</strong> · {issue.error}</p>
                      <p class="text-txt-muted break-all">{path}</p>
                      <Show when={fileManager.discoveredFiles().some(file => file.path === path)}>
                        <button class="btn btn-secondary btn-sm" disabled={hashManager.activeBatches().some(batch => !batch.done)}
                          onClick={() => void hashManager.retryVerification(path)}>Retry with {hashManager.selectedHashAlgorithm()}</button>
                      </Show>
                    </section>
                  }</For>
                  <Show when={!jobErrors()}>No current job errors</Show>
                  <button class="block text-accent" onClick={() => showPanel("dashboard")}>Review project health</button>
                </div>
              </Show>
            </Show>
            <Show when={leftPanelTab() === "evidence" && projectManager.hasProject()}>
              <div class="flex flex-wrap gap-1 p-2 border-b border-border text-xs max-h-[45%] overflow-auto">
                <details class="w-full">
                  <summary class="text-accent cursor-pointer font-semibold">Add evidence</summary>
                  <div class="grid gap-1 max-h-48 overflow-auto py-1">
                    <button class="btn btn-secondary btn-sm" onClick={() => browseSources(false)}>Forensic images</button>
                    <button class="btn btn-secondary btn-sm" onClick={() => browseSources(true)}>Evidence folders</button>
                    <button class="btn btn-secondary btn-sm" onClick={() => showPanel("drives")}>Physical drives and volumes</button>
                    <button class="btn btn-secondary btn-sm" onClick={actions.evidence_collection.run}>Collect evidence</button>
                    <button class="btn btn-secondary btn-sm" onClick={() => changeLocation("processed_db_path")}>Import processed databases…</button>
                    <button class="btn btn-secondary btn-sm" onClick={() => changeLocation("case_documents_path")}>Set case documents folder…</button>
                    <button class="btn btn-secondary btn-sm" onClick={() => showPanel("dashboard")}>Manage project folders</button>
                  </div>
                </details>
                <button class="btn btn-secondary btn-sm" disabled={!fileManager.selectedFiles().size} onClick={actions.hash_selected.run}>Verify selected ({fileManager.selectedFiles().size})</button>
                <button class="btn btn-secondary btn-sm" disabled={!fileManager.discoveredFiles().length} onClick={actions.hash_all.run}>Verify all ({fileManager.discoveredFiles().length})</button>
                <button class="btn btn-secondary btn-sm" onClick={actions.collection_list.run}>Existing collections</button>
              </div>
            </Show>
            <div class="flex-1 flex flex-col min-h-0" classList={{hidden: leftPanelTab() === "activity" && activityView() !== "History"}}>
            <LeftPanelContent
              leftPanelMode={leftPanelMode}
              leftPanelTab={leftPanelTab}
              bookmarkNotesTab={bookmarkNotesTab}
              setBookmarkNotesTab={setBookmarkNotesTab}
              discoveredFiles={fileManager.discoveredFiles}
              activeFile={fileManager.activeFile}
              busy={fileManager.busy}
              onSelectContainer={file => { setReportsVisible(false); setOverview(false); entryNav.handleSelectEvidenceFile(file); }}
              onSelectEntry={openReviewFile}
              onIntegrityFinding={openIntegrityFinding}
              onOpenFinding={(entry, context) => openReviewFile(entry, savedFocus(context))}
              typeFilter={fileManager.typeFilter}
              onToggleTypeFilter={(type) => fileManager.toggleTypeFilter(type)}
              onClearTypeFilter={() => fileManager.setTypeFilter(null)}
              containerStats={fileManager.containerStats}
              onOpenNestedContainer={entryNav.handleOpenNestedContainer}
              treeExpansionState={treeExpansionState}
              onTreeExpansionStateChange={setTreeExpansionState}
              selectedFiles={fileManager.selectedFiles}
              fileHashMap={hashManager.fileHashMap}
              hashHistory={hashManager.hashHistory}
              fileStatusMap={fileManager.fileStatusMap}
              fileInfoMap={fileManager.fileInfoMap}
              onToggleFileSelection={(path) => fileManager.toggleFileSelection(path)}
              onHashFile={(file) => hashManager.hashSingleFile(file)}
              onContextMenu={(file, e) => {
                fileManager.setActiveFile(file);
                const items = getFileContextMenuItems(fileManager.activeFile);
                // In Acquire browse mode, add acquisition selection items
                if (isAcquireBrowse()) {
                  const isSelected = fileManager.selectedFiles().has(file.path);
                  items.push(
                    { id: "sep-acq", label: "", separator: true },
                    isSelected
                      ? { id: "remove-acquisition", label: "Remove from Acquisition", icon: "❌", onSelect: () => fileManager.toggleFileSelection(file.path) }
                      : { id: "add-acquisition", label: "Add to Acquisition", icon: "📦", onSelect: () => fileManager.toggleFileSelection(file.path) },
                  );
                }
                fileContextMenu.open(e, items);
              }}
              allFilesSelected={fileManager.allFilesSelected}
              onToggleSelectAll={() => fileManager.toggleSelectAll()}
              setActiveFile={fileManager.setActiveFile}
              processedDbManager={processedDbManager}
              onSelectProcessedDb={entryNav.handleSelectProcessedDb}
              onOpenProcessedDatabase={(db) => centerPaneTabs.openProcessedDatabase(db)}
              caseDocumentsPath={caseDocumentsPath}
              docsVersion={docsVersion()}
              stableCaseDocsPath={stableCaseDocsPath}
              caseDocuments={caseDocuments}
              setCaseDocuments={setCaseDocuments}
              onDocumentSelect={entryNav.handleCaseDocumentSelect}
              projectManager={projectManager}
              toast={toast}
              onNavigateTab={showPanel}
              onSearch={isFullEdition() ? actions.open_search.run : undefined}
              health={<ProjectHealth review={<>
                <Show when={isFullEdition() && isTauri && fileManager.discoveredFiles().length}>
                  <button class="text-accent hover:underline" onClick={()=>{
                    showPanel("dashboard");
                    integrity.navigate(true,integrity.running());
                  }}>
                    {integrity.running()?"View integrity check":"Review evidence integrity"}
                  </button>
                </Show>
                <Resume reviews={reviewList()} sources={fileManager.discoveredFiles()} reviewed={reviewedSources()} offline={availability.offline()}
                  search={captureSearch?.().query??restoredWorkspace()?.search?.query??""}
                  findings={[...(projectManager.project()?.bookmarks??[]),...(projectManager.project()?.notes??[])]}
                  open={openReviewFile} openFinding={openFinding} openSearch={actions.open_search.run}
                  openSource={file=>{showPanel("evidence");void entryNav.handleSelectEvidenceFile(file);}}
                  timeline={()=>{showPanel("activity");setActivityView("Timeline");}} />
                <FileReview files={reviewList()} open={openReviewFile}/>
                <SourceReview files={fileManager.discoveredFiles()} reviewed={reviewedSources()}
                offline={availability.offline()}
                open={file=>{showPanel("evidence"); void entryNav.handleSelectEvidenceFile(file);}}
                change={(file,checked)=>{
                  const next = new Set(reviewedSources());
                  if (checked) next.add(sourceKey(file)); else next.delete(sourceKey(file));
                  setReviewedSources(next);
                  projectManager.logActivity("file",checked?"reviewed":"reopened",checked?"Marked source reviewed":"Reopened source for review",file.path);
                }} /></>} index={searchIndex} availability={availability} desktop={isTauri}
                files={fileManager.discoveredFiles().length} scanning={fileManager.scanningEvidence()}
                running={activityProgressItems().length} errors={jobErrors()} onJobs={openJobs}
                onRescan={handleScanEvidence} onAdd={() => browseSources(false)} />}
              indexStatus={() => searchIndex.indexError() ? "Limited coverage"
                : searchIndex.indexing() ? "Indexing…" : searchIndex.opening() ? "Opening index…"
                : searchIndex.indexReady() ? undefined : "Index unavailable"}
              verificationErrors={hashManager.verificationErrors}
              canBrowseEvidence={true}
              onExport={workspaceMode.isModuleEnabled("reportExport") ? actions.export_selected.run : undefined}
              onHistory={() => { setOverview(false); setReportsVisible(true); }}
              findingsFilter={findingsFilter()} pendingOnly={pendingOnly()}
              onFindingsFilter={(filter,pending)=>{setFindingsFilter(filter);setPendingOnly(pending);}}
              onFindingReport={isFullEdition() ? findings => {
                setRevision(undefined);
                setSelectedFindings(findings);
                setInitialReportType("forensic_examination");
                setShowReportWizard(true);
              } : undefined}
              onReport={() => { setInitialReportType("forensic_examination"); setShowReportWizard(true); }}
              onExportSources={handleExportSources}
              onSourceAdd={handleSourceAdd}
              onSourceRemove={handleSourceRemove}
              onOpenProject={handleLoadProject}
              onNewProject={handleNewProject}
            />
            </div>
          </aside>
        </Show>

        {/* Left Resize Handle */}
        <div 
          class="resize-handle" 
          classList={{ collapsed: leftCollapsed() }}
          onMouseDown={panels.left.startDrag}
          onClick={() => leftCollapsed() && setLeftCollapsed(false)}
          onDblClick={panels.left.toggleCollapsed}
        >
          <Show when={leftCollapsed()}>
            <span class="expand-icon">›</span>
          </Show>
        </div>

        {/* Center Panel - Unified tabbed interface */}
        <section class="center-panel relative" id="main-content">
          <Show when={isFullEdition() && projectManager.hasProject()}>
            <nav aria-label="Investigation layouts" class="flex flex-wrap items-center gap-2 px-3 py-1 border-b border-border text-xs bg-bg-secondary">
              <span class="text-txt-muted">Layout</span>
              <For each={layouts}>{name=>
                <button class="rounded px-2 py-1 hover:bg-bg-panel" aria-pressed={layout()===name} classList={{"bg-accent/15 text-accent":layout()===name}} onClick={()=>applyLayout(name)}>{name}</button>
              }</For>
              <Show when={layout()}>{name=><>
                <button class="ml-auto text-accent" title={"Remember these panel sizes and visibility for "+name()} onClick={()=>saveLayout(name())}>Save layout</button>
                <button onClick={()=>applyLayout(name(),true)}>Reset</button>
              </>}</Show>
            </nav>
          </Show>
          <div class="relative flex flex-col flex-1 min-h-0">
          <Show when={reportsVisible() && projectManager.hasProject()}>
            <ReportHistory
              records={projectManager.project()?.reports ?? []}
              issued={issued()}
              onClose={() => setReportsVisible(false)}
              onFindings={actions.show_bookmarks.run}
              onProject={() => showPanel("dashboard")}
              onNew={data => {
                setRevision(data);
                setInitialReportType(data?.reportType);
                setShowReportWizard(true);
              }}
            />
          </Show>
          <Show when={centerPaneTabs.activeTab() && !reportsVisible() && !overview()}>
            <nav class="flex flex-wrap shrink-0 items-center px-3 py-1 gap-x-3 gap-y-1 text-xs border-b border-border" aria-label="Review navigation">
              <div class="flex items-center gap-3 min-w-0 flex-1 basis-72">
              <button disabled={adjacent(-1) < 0} class="disabled:opacity-40" onClick={() => travel(-1)}>← Back</button>
              <button disabled={adjacent(1) < 0} class="disabled:opacity-40" onClick={() => travel(1)}>Forward →</button>
              <button class="text-accent truncate" onClick={() => showPanel("dashboard")}>{projectManager.projectName()}</button>
              <Show when={centerPaneTabs.activeTab()?.entry}>{entry =>
                <button class="text-accent truncate" title={entry().containerPath} onClick={() => {
                  const file = parentFileForEntry(entry());
                  if (file) { showPanel("evidence"); centerPaneTabs.openEvidenceFile(file); }
                }}>↑ {getBasename(entry().containerPath)}</button>
              }</Show>
              <span class="truncate">{centerPaneTabs.activeTab()?.title}</span>
              </div>
              <Show when={reviewEntry()}>{entry=>
                <ReviewDecision value={records().get(fileKey(entry()))?.status ?? "Pending"}
                  change={decision => assess(entry(), decision)} />
              }</Show>
            </nav>
          </Show>
          <Show when={lastResult() && !overview() && !reportsVisible()}>
            <div class="flex gap-3 items-center border-b border-border px-3 py-1 text-xs">
              <button class="text-accent shrink-0" onClick={actions.open_search.run}>← Back to results</button>
              <span class="truncate">{lastResult()}</span>
              <button class="ml-auto" aria-label="Dismiss search return" onClick={() => setLastResult("")}>×</button>
            </div>
          </Show>
          <Show when={overview() && !reportsVisible() && centerPaneTabs.activeTab()}>
            <div class="absolute inset-0 z-10 bg-bg-panel overflow-auto p-5">
              <p class="text-xs text-txt-muted">{projectManager.modified() ? "Unsaved changes" : "Saved"} · {projectManager.bookmarkCount()} {projectManager.bookmarkCount() === 1 ? "bookmark" : "bookmarks"} · {projectManager.noteCount()} {projectManager.noteCount() === 1 ? "note" : "notes"}</p>
              <button class="btn btn-primary my-3 max-w-full truncate" onClick={() => showPanel("evidence")}>Resume {centerPaneTabs.activeTab()?.title}</button>
              <EmptyStateProjectActive projectName={projectManager.projectName} projectRoot={projectManager.rootPath}
                evidenceCount={() => fileManager.discoveredFiles().length} actions={projectActionsForHome} />
            </div>
          </Show>
          <div class="flex-1 min-h-0" inert={reportsVisible() || (overview() && !!centerPaneTabs.activeTab())}>
          <ViewerContext.Provider value={viewerMemory}>
          <CenterPane
            tabs={centerPaneTabs.tabs}
            activeTabId={centerPaneTabs.activeTabId}
            onTabSelect={activateTab}
            onTabClose={closeInvestigationTab}
            onTabsChange={centerPaneTabs.setTabs}
            viewMode={centerPaneTabs.viewMode}
            onViewModeChange={centerPaneTabs.setViewMode}
            onOpenProject={handleLoadProject}
            onNewProject={handleNewProject}
            projectName={projectManager.projectName}
            projectRoot={() => projectManager.projectLocations()?.project_root || projectManager.rootPath()}
            projectActions={projectActionsForHome}
            evidenceCount={() => fileManager.discoveredFiles().length}
          >
            {/* Content based on active tab type and view mode */}
            <Show when={centerPaneTabs.activeTab()}>
              {(tab) => (
                <>
                  {/* Evidence file tabs - show DetailPanel (handles all view modes internally) */}
                  <Show keyed when={activeCenterEvidenceFile()}>
                    {(activeEvidenceFile) => (
                      <DetailPanel {...sharedDetailPanelProps(activeEvidenceFile)} />
                    )}
                  </Show>
                  
                  {/* Case document tabs - show ContainerEntryViewer using stored entry */}
                  <Show when={tab().type === "document" && tab().documentEntry}>
                    <ContainerEntryViewer
                      entry={tab().documentEntry!}
                      textPositions={textPositions}
                      viewMode={entryContentViewMode()}
                      onBack={() => {
                        closeInvestigationTab(tab().id);
                      }}
                      onViewModeChange={mode => {
                        reviewModes.set(tab().id, mode);
                        setEntryContentViewMode(mode);
                      }}
                      onMetadata={setActiveViewerMetadata}
                      onBookmarkEntry={projectManager.hasProject() ? setBookmarkEntry : undefined}
                      onBookmarkSelection={handleBookmarkSelection}
                      onNoteFromSelection={handleNoteFromSelection}
                      onSearchSelection={handleSearchSelection}
                    />
                  </Show>
                  
                  {/* Container entry tabs - show ContainerEntryViewer */}
                  <Show when={tab().type === "entry" && tab().entry}>
                    <ExaminationView entry={tab().entry!} enabled={isFullEdition() && isTauri && projectManager.hasProject()}
                      projectPath={projectManager.projectPath() ?? undefined}
                      initialId={focusFor(tab().entry!)?.initialId} query={focusFor(tab().entry!)?.query}
                      coverage={focusFor(tab().entry!)?.coverage}
                      onBookmark={item => saveExamination(tab().entry!, item)}
                      onTimeline={item => saveExamination(tab().entry!, item, true)}>
                    <ContainerEntryViewer
                      entry={tab().entry!}
                      textPositions={textPositions}
                      viewMode={entryContentViewMode()}
                      onBack={() => closeInvestigationTab(tab().id)}
                      onViewModeChange={mode => {
                        reviewModes.set(tab().id, mode);
                        setEntryContentViewMode(mode);
                      }}
                      onMetadata={setActiveViewerMetadata}
                      onBookmarkEntry={projectManager.hasProject() ? setBookmarkEntry : undefined}
                      onBookmarkSelection={handleBookmarkSelection}
                      onNoteFromSelection={handleNoteFromSelection}
                      onSearchSelection={handleSearchSelection}
                    />
                    </ExaminationView>
                  </Show>
                  
                  {/* Processed database tabs */}
                  <Show when={tab().type === "processed" && tab().processedDb}>
                    <Suspense fallback={<div class="flex items-center justify-center h-full text-txt-muted text-sm">Loading database viewer…</div>}>
                      <ProcessedDetailPanel
                        database={tab().processedDb!}
                        caseInfo={processedDbManager.selectedCaseInfo()}
                        categories={processedDbManager.selectedCategories()}
                        loading={processedDbManager.isSelectedLoading()}
                        detailView={processedDbManager.detailView()}
                        onDetailViewChange={(view: DetailViewType) => processedDbManager.setDetailView(view)}
                      />
                    </Suspense>
                  </Show>
                  
                  {/* Export tab */}
                  <Show when={tab().type === "export"}>
                    <ExportPanel
                      initialSources={fileManager.discoveredFiles()
                        .filter(f => fileManager.selectedFiles().has(f.path))
                        .map(f => f.path)
                      }
                      initialExaminerName={projectManager.project()?.owner_name || projectManager.project()?.current_user || undefined}
                      caseNumber={projectManager.caseNumber() || undefined}
                      projectName={projectManager.projectName() || undefined}
                      initialDestination={projectManager.projectLocations()?.exports_path || ""}
                      pendingDriveSources={pendingDriveSources}
                      pendingExportMode={pendingExportMode}
                      pendingDestination={pendingDestination}
                      pendingRemoveSources={pendingRemoveSources}
                      onPendingSourcesConsumed={() => { setPendingDriveSources([]); setPendingExportMode(null); setPendingDestination(""); }}
                      onPendingRemoveConsumed={() => setPendingRemoveSources([])}
                      onComplete={(outputPath) => {
                        toast.success("Export Complete", `Files exported to: ${outputPath}`);
                        registerAcquisitionOutput(outputPath);
                      }}
                      onActivityCreate={(activity) => {
                        setActivities(list => [...list, activity]);
                        // Open right panel to show activity
                        setRightCollapsed(false);
                        // Directly set view mode to export
                        setCurrentViewMode("export");
                        setRequestViewMode("export");
                      }}
                      onActivityUpdate={(id, updates) => {
                        setActivities(list =>
                          list.map(a => a.id === id ? { ...a, ...updates } : a)
                        );
                      }}
                      activeTriageActivity={activeTriageActivity}
                    />
                  </Show>
                  
                  {/* Evidence collection tabs */}
                  <Show when={tab().type === "collection"}>
                    <Suspense fallback={<div class="flex items-center justify-center h-full text-txt-muted text-sm">Loading evidence collection…</div>}>
                      <Show when={tab().collectionListView} fallback={
                        <EvidenceCollectionPanel
                          caseNumber={projectManager.caseNumber() || undefined}
                          projectName={projectManager.projectName() || undefined}
                          examinerName={projectManager.project()?.owner_name || projectManager.project()?.current_user || undefined}
                          collectionId={tab().collectionId}
                          readOnly={tab().collectionReadOnly}
                          discoveredFiles={fileManager.discoveredFiles()}
                          fileInfoMap={fileManager.fileInfoMap()}
                          onClose={() => closeInvestigationTab(tab().id)}
                          onOpenCollection={(id, ro) => centerPaneTabs.openEvidenceCollection(id, ro)}
                          onLinkedNodesChange={setLinkedDataNodes}
                        />
                      }>
                        <EvidenceCollectionListPanel
                          projectName={projectManager.projectName() || undefined}
                          onOpenCollection={(id, ro) => centerPaneTabs.openEvidenceCollection(id, ro)}
                          onNewCollection={actions.evidence_collection.run}
                          onExport={async (id, format) => {
                            const { exportEvidenceCollection } = await import("./components/report/wizard/cocDbSync");
                            const path = await exportEvidenceCollection(id, format, projectManager.caseNumber() || undefined);
                            if (path) {
                              toast.success(`${format.toUpperCase()} Exported`, `Saved to ${getBasename(path)}`);
                            }
                          }}
                        />
                      </Show>
                    </Suspense>
                  </Show>
                  
                  {/* Help & documentation tab */}
                  <Show when={tab().type === "help"}>
                    <HelpPanel />
                  </Show>
                </>
              )}
            </Show>
            
            {/* Fallback when no tabs or no active tab - show empty state or legacy DetailPanel */}
            <Show when={!centerPaneTabs.activeTab() && fileManager.activeFile()}>
              <DetailPanel
                {...sharedDetailPanelProps(fileManager.activeFile()!)}
                onTransferStart={() => {
                  // Open right panel when transfer starts to show progress
                  setRightCollapsed(false);
                }}
              />
            </Show>
          </CenterPane>
          </ViewerContext.Provider>
          </div>
          </div>
        </section>

        {/* Right Resize Handle */}
        <div 
          class="resize-handle" 
          classList={{ collapsed: rightCollapsed() }}
          onMouseDown={panels.right.startDrag}
          onClick={() => rightCollapsed() && setRightCollapsed(false)}
          onDblClick={panels.right.toggleCollapsed}
        >
          <Show when={rightCollapsed()}>
            <span class="expand-icon">‹</span>
          </Show>
        </div>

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
      </main>
      </Show>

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
    </div>
    </IntegrityContext.Provider>
  );
}

export default App;
