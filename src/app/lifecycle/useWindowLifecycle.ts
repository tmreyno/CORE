// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { useDatabaseEffects } from "@/hooks";
import { useAppLifecycle } from "@/app/hooks/useAppLifecycle";
import type { AppServices } from "@/app/useAppServices";
import { log } from "@/app/appLog";
import type { ViewerActions } from "@/app/navigation/useViewerActions";
import type { ProjectWorkflow } from "@/app/lifecycle/useProjectWorkflow";
import type { Workspace } from "@/app/layout/useWorkspace";

export function useWindowLifecycle({ services, workspace, viewer, projects }: {
  services: AppServices;
  viewer: ViewerActions;
  projects: ProjectWorkflow;
  workspace: Workspace;
}) {
  const { db, fileManager, t0, projectManager, workspaceProfiles, preferences } = services;
  const { tour } = viewer;
  const { getSaveOptions, projectActionBusy } = projects;
  const { showProjectWizard, setShowWelcomeModal } = workspace.modals;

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

  return { isCompact };
}

export type WindowLifecycle = ReturnType<typeof useWindowLifecycle>;
