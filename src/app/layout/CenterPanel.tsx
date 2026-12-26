// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { For, Show, lazy, Suspense } from "solid-js";
import { EmptyStateProjectActive } from "@/features/workspace/components/layout/center-pane/EmptyStateProjectActive";
import { ReportHistory } from "@/features/reporting/components/report/ReportHistory";
import { type DetailViewType } from "@/hooks";
import { ExaminationView } from "@/features/examination/components/ExaminationView";
import { isTauri } from "@/utils/platform";
import { DetailPanel, ContainerEntryViewer, CenterPane, ExportPanel } from "@/components";
import { HelpPanel } from "@/features/onboarding/components/HelpPanel";
import { ViewerContext } from "@/features/workspace/components/investigation/viewerMemory";
import { fileKey, layouts, verdicts, type Verdict } from "@/features/workspace/components/investigation/Workspace";
import { getBasename } from "@/utils/pathUtils";
import { isFullEdition } from "@/utils/edition";
import type { AppShellState } from "../useAppShell";

// ============================================================================
// Lazy-loaded Components (Code Splitting)
// These are heavy components that aren't needed on initial render
// ============================================================================
const ProcessedDetailPanel = lazy(() => import("@/features/processed/components/ProcessedDetailPanel").then(m => ({ default: m.ProcessedDetailPanel })));
const EvidenceCollectionPanel = lazy(() => import("@/features/collections/components/EvidenceCollectionPanel").then(m => ({ default: m.EvidenceCollectionPanel })));
const EvidenceCollectionListPanel = lazy(() => import("@/features/collections/components/EvidenceCollectionListPanel").then(m => ({ default: m.EvidenceCollectionListPanel })));

export function CenterPanel(props: { shell: AppShellState }) {
  const {
    services, workspace, acquisition, tabs, sources, viewer, projects, navigation, shortcuts, detail,
  } = props.shell;
  const { projectManager, fileManager, processedDbManager, toast } = services;
  const {
    layout, reportsVisible, issued, setReportsVisible, showPanel, setRevision, setInitialReportType,
    overview, records, lastResult, setLastResult, viewerMemory, setLinkedDataNodes,
  } = workspace;
  const { setShowReportWizard } = workspace.modals;
  const {
    entryContentViewMode, setEntryContentViewMode, setCurrentViewMode, setRequestViewMode,
  } = workspace.views;
  const { setCollapsed: setRightCollapsed } = workspace.panels.right;
  const { applyLayout, saveLayout, actions, parentFileForEntry, reviewEntry, assess, focusFor, saveExamination } = navigation;
  const {
    centerPaneTabs, adjacent, travel, activateTab, closeInvestigationTab, textPositions, reviewModes,
    setActiveViewerMetadata,
  } = tabs;
  const { projectActionsForHome } = shortcuts;
  const { handleLoadProject, handleNewProject } = projects;
  const { activeCenterEvidenceFile, sharedDetailPanelProps } = detail;
  const { setBookmarkEntry, handleBookmarkSelection, handleNoteFromSelection, handleSearchSelection } = viewer;
  const {
    pendingDriveSources, pendingExportMode, pendingDestination, pendingRemoveSources,
    setPendingDriveSources, setPendingExportMode, setPendingDestination, setPendingRemoveSources,
    setActivities, activeTriageActivity,
  } = acquisition;
  const { registerAcquisitionOutput } = sources;

  return (
    <>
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
          <nav class="flex shrink-0 items-center px-3 py-1 gap-3 text-xs border-b border-border" aria-label="Review navigation">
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
            <Show when={reviewEntry()}>{entry=>
              <label class="ml-auto inline-flex items-center gap-1 shrink-0">File review
                <select aria-label="File review status" class="bg-bg-secondary rounded px-1 py-1"
                  value={records().get(fileKey(entry()))?.status??"Pending"} onChange={e=>assess(entry(),e.currentTarget.value as Verdict)}>
                  <For each={verdicts}>{s=><option value={s}>{s}</option>}</For>
                </select>
              </label>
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
            <p class="text-xs text-txt-muted">{projectManager.modified() ? "Unsaved changes" : "Saved"} · {projectManager.bookmarkCount()} bookmarks · {projectManager.noteCount()} notes</p>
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
                  <ExaminationView
                    entry={tab().entry!}
                    enabled={isFullEdition() && isTauri && projectManager.hasProject()}
                    projectPath={projectManager.projectPath() ?? undefined}
                    initialId={focusFor(tab().entry!)?.initialId}
                    query={focusFor(tab().entry!)?.query}
                    coverage={focusFor(tab().entry!)?.coverage}
                    onBookmark={item => saveExamination(tab().entry!, item)}
                    onTimeline={item => saveExamination(tab().entry!, item, true)}
                  >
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
                          const { exportEvidenceCollection } = await import("@/features/chain-of-custody/index");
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
    </>
  );
}
