// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal, createEffect, createMemo, on } from "solid-js";
import { createIntegrityReview } from "@/features/integrity/integrity";
import type { ExaminationFocus } from "@/features/examination/components/navigation";
import { readWorkspace, type SearchResume } from "@/features/projects/state/reviewWorkspace";
import { useEvidenceAvailability } from "@/features/evidence/hooks/useEvidenceAvailability";
import { useAppState } from "@/hooks";
import { useDualPanelResize } from "@/shared/hooks/usePanelResize";
import type { ViewerMetadata } from "@/types/viewerMetadata";
import { ViewerMemory } from "@/features/workspace/components/investigation/viewerMemory";
import {
  restoreFiles, layouts, type ReviewFile, type Layout, type SavedLayout,
} from "@/features/workspace/components/investigation/Workspace";
import { log } from "@/app/appLog";
import type { AppServices } from "@/app/useAppServices";

export function useWorkspace({ services, reviewChanged }: {
  services: AppServices;
  reviewChanged: () => void;
}) {
  const { t0, projectManager, fileManager, hashManager, searchIndex } = services;

  const panels = useDualPanelResize({
    left: { initialWidth: 344, minWidth: 292, maxWidth: 600, startCollapsed: false },
    right: { initialWidth: 320, minWidth: 150, maxWidth: 500, startCollapsed: false },
  });
  const appState = useAppState();
  const { setLeftPanelMode, setLeftPanelTab } = appState.leftPanel;
  const { setShowSearchPanel, setShowReportWizard } = appState.modals;
  const { setCollapsed: setLeftCollapsed } = panels.left;
  log.debug(`UI state & panels initialized (+${(performance.now() - t0).toFixed(1)}ms)`);

  const [bookmarkNotesTab, setBookmarkNotesTab] = createSignal<"all" | "bookmarks" | "notes">("all");
  const [selectedFindings,setSelectedFindings] = createSignal<import("@/features/reporting/components/report/types").Finding[]>();
  const [revision, setRevision] = createSignal<import("@/features/reporting/components/report/wizard/revision").Revision>();
  const [issued, setIssued] = createSignal<import("@/types/project").ProjectReportRecord>();
  const [evidenceEventRequest, requestEvidenceEvents] = createSignal(0);
  const [searchInitialSource, setSearchInitialSource] = createSignal<string>();
  const [inspection, setInspection] = createSignal<{ key: string; focus: ExaminationFocus }>();
  const [activityView, setActivityView] = createSignal<"Timeline" | "History" | "Running" | "Errors">("Timeline");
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
  const showPanel = (tab: import("@/features/workspace/components/layout/Sidebar").LeftPanelTab) => {
    setLeftCollapsed(false);
    setReportsVisible(false);
    setOverview(tab === "dashboard");
    setLeftPanelTab(tab);
  };

  // Viewer metadata for right panel (emitted by ContainerEntryViewer)
  const [viewerMetadata, setViewerMetadata] = createSignal<ViewerMetadata | null>(null);

  // Linked data nodes for right panel (emitted by EvidenceCollectionPanel)
  const [linkedDataNodes, setLinkedDataNodes] = createSignal<import("@/features/collections/components/LinkedDataTree").LinkedDataNode[]>([]);

  // Report wizard: optional pre-selected report type from sidebar context menu
  const [initialReportType, setInitialReportType] = createSignal<import("@/features/reporting/components/report/types").ReportType | undefined>(undefined);

  // Search: initial query from text selection in viewers
  const [searchInitialQuery, setSearchInitialQuery] = createSignal<string | undefined>(undefined);

  const registerSearch = (getter: (() => SearchResume) | undefined) => {
    searchOwner = workspaceOwner();
    captureSearch = getter;
  };
  const getProjectSearchSnapshot = () => searchOwner === workspaceOwner() ? captureSearch?.() : undefined;
  const getSearchSnapshot = () => captureSearch?.();

  return {
    ...appState, integrity, showPanel, caseIdentity, workspaceOwner, restoredWorkspace, setOverview, setReportsVisible,
    setViewerMetadata, setActivityView, setLinkedDataNodes, setSearchInitialQuery, reportsVisible,
    overview, bookmarkNotesTab, findingsFilter, pendingOnly, getSearchSnapshot, getProjectSearchSnapshot, lastResult,
    reviewedSources, viewerMemory, records, layout, presets, activityView, setBookmarkNotesTab,
    setRecords, setPendingOnly, setFindingsFilter, setLayout, setPresets, panels, registerSearch,
    setLastResult, searchInitialQuery, revision, selectedFindings, availability, setRevision,
    setSelectedFindings, setIssued, initialReportType, setInitialReportType, setReviewedSources, issued,
    viewerMetadata, linkedDataNodes, inspection, setInspection, evidenceEventRequest, requestEvidenceEvents,
    searchInitialSource, setSearchInitialSource,
  };
}

export type Workspace = ReturnType<typeof useWorkspace>;
