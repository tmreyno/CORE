// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { isAcquireEdition } from "@/utils/edition";
import AcquireLayout from "@/features/acquisition/components/AcquireLayout";
import type { AppShellState } from "../useAppShell";

export function AcquisitionHome(props: { shell: AppShellState }) {
  const { services, workspace, acquisition, sources, projects } = props.shell;
  const { setShowSettingsPanel, setShowCommandPalette } = workspace.modals;
  const { openGuide, registerAcquisitionOutput, acquireSessionWriter } = sources;
  const { handleLoadProject, handleOpenRecentProject, handleNewProject } = projects;
  const {
    sessionManager, acquireHasProject, setActivities, acquireView, setAcquireView, acquireExportMode,
    setAcquireExportMode, portableMode, activeTriageActivity,
  } = acquisition;
  const { projectManager, fileManager, toast, hashManager } = services;

  return (
    <>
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
    </>
  );
}
