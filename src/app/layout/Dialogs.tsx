// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Show } from "solid-js";
import { searchEntry } from "@/app/hooks/useAppActions";
import { AppModals } from "@/components";
import { AppSecondaryModals } from "@/features/workspace/components/layout/AppSecondaryModals";
import { entryTarget } from "@/features/bookmarks/components/bookmarks/entryTarget";
import { BookmarkEditDialog } from "@/features/bookmarks/components/bookmarks/BookmarkEditDialog";
import { isAcquireEdition } from "@/utils/edition";
import StartSessionDialog from "@/features/acquisition/components/StartSessionDialog";
import type { AppShellState } from "../useAppShell";

export function Dialogs(props: { shell: AppShellState }) {
  const { services, workspace, acquisition, sources, progress, viewer, projects, shortcuts } = props.shell;
  const {
    bookmarkEntry, setBookmarkEntry, handleSearch, handleSearchResultSelect, fileContextMenu,
    saveContextMenu, tour,
  } = viewer;
  const { projectManager, toast, preferences, searchIndex, fileManager, hashManager } = services;
  const {
    setBookmarkNotesTab, showPanel, restoredWorkspace, registerSearch, setLastResult, setReportsVisible,
    searchInitialSource, setSearchInitialSource, getSearchSnapshot,
    setOverview, searchInitialQuery, setSearchInitialQuery, caseIdentity, revision, selectedFindings,
    availability, setRevision, setSelectedFindings, setIssued, initialReportType, setInitialReportType,
  } = workspace;
  const {
    showCommandPalette, setShowCommandPalette, showShortcutsModal, setShowShortcutsModal,
    showPerformancePanel, setShowPerformancePanel, showSettingsPanel, setShowSettingsPanel,
    showSearchPanel, setShowSearchPanel, showDedupPanel, setShowDedupPanel, showWelcomeModal,
    setShowWelcomeModal, showProjectWizard, setShowProjectWizard, showUserConfirmModal,
    setShowUserConfirmModal, userConfirmAction, userConfirmProjectName, showReportWizard,
    setShowReportWizard, showUpdateModal, setShowUpdateModal, showMergeWizard, setShowMergeWizard,
    showImportWizard, setShowImportWizard, showRecoveryModal, setShowRecoveryModal,
  } = workspace.modals;
  const { pendingProjectRoot, setPendingProjectRoot } = workspace.project;
  const { paletteDefaults, paletteBindings } = shortcuts;
  const {
    reviewChanged, handleNewProject, handleLoadProject, handleOpenRecentProject, setPendingSources,
    pendingSources, handleProjectSetupComplete,
  } = projects;
  const { welcomeModalRecentProjects } = progress;
  const { showAcquireSessionDialog, setShowAcquireSessionDialog, sessionManager } = acquisition;
  const { handleCreateSession } = sources;

  return (
    <>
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
        registerSearch={registerSearch}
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
            handleSearchResultSelect(hit, {
              initialId: hit.pageNumber ? "page:" + hit.pageNumber : undefined,
              query: hit.matchType === "content" ? getSearchSnapshot()?.query : undefined,
              coverage: hit.coverage,
            });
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
    </>
  );
}
