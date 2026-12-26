// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { For, Show } from "solid-js";
import { RunningJobs } from "@/features/activity/components/activity/RunningJobs";
import { SourceReview } from "@/features/projects/components/project-dashboard/SourceReview";
import { sourceKey } from "@/features/projects/state/reviewWorkspace";
import { ProjectHealth } from "@/features/projects/components/project-dashboard/ProjectHealth";
import { IndexControls } from "@/features/search/components/IndexControls";
import { LeftPanelContent } from "@/components";
import { FileReview, Resume, Timeline } from "@/features/workspace/components/investigation/Workspace";
import { getBasename } from "@/utils/pathUtils";
import { savedFocus } from "@/features/examination/components/navigation";
import { isFullEdition } from "@/utils/edition";
import { isTauri } from "@/utils/platform";
import type { AppShellState } from "../useAppShell";

export function LeftPane(props: { shell: AppShellState }) {
  const {
    services, workspace, acquisition, tabs, sources, progress, viewer, projects, navigation,
  } = props.shell;
  const { collapsed: leftCollapsed, width: leftWidth } = workspace.panels.left;
  const { leftPanelTab, leftPanelMode } = workspace.leftPanel;
  const {
    setShowRecoveryModal, setShowMergeWizard, setShowSettingsPanel, setShowReportWizard,
  } = workspace.modals;
  const {
    showPanel, activityView, setActivityView, bookmarkNotesTab, setBookmarkNotesTab, setReportsVisible,
    setOverview, reviewedSources, availability, integrity, getSearchSnapshot, restoredWorkspace,
    setReviewedSources, findingsFilter, pendingOnly, setFindingsFilter, setPendingOnly, setRevision,
    setSelectedFindings, setInitialReportType, evidenceEventRequest, requestEvidenceEvents,
  } = workspace;
  const { treeExpansionState, setTreeExpansionState } = workspace.views;
  const { caseDocumentsPath, caseDocuments, setCaseDocuments } = workspace.project;
  const { isAcquireBrowse } = acquisition;
  const {
    projectManager, searchIndex, hashManager, fileManager, processedDbManager, toast, workspaceMode,
  } = services;
  const {
    handleSaveProject, handleSaveProjectAs, browseSources, docsVersion, handleScanEvidence,
    handleLoadProject, handleNewProject,
  } = projects;
  const {
    changeLocation, eventTarget, actions, entryNav, openReviewFile, getFileContextMenuItems, reviewList,
    openFinding, openIntegrityFinding, timelineEvents,
  } = navigation;
  const { centerPaneTabs } = tabs;
  const { activityProgressItems, openJobs, failedActivities, jobErrors, stableCaseDocsPath } = progress;
  const { fileContextMenu } = viewer;
  const { handleExportSources, handleSourceAdd, handleSourceRemove } = sources;

  return (
    <>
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
                search={getSearchSnapshot()?.query??restoredWorkspace()?.search?.query??""}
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
    </>
  );
}
