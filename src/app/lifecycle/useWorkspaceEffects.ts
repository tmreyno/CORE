// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createEffect, on } from "solid-js";
import { TAB_MODULE_MAP } from "@/hooks";
import { getPreference } from "@/features/settings/components/preferences";
import { isFullEdition } from "@/utils/edition";
import type { AppServices } from "@/app/useAppServices";
import type { AcquisitionState } from "@/app/useAcquisitionState";
import type { Workspace } from "@/app/layout/useWorkspace";

export function useWorkspaceEffects({ services, workspace, acquisition }: {
  services: AppServices;
  acquisition: AcquisitionState;
  workspace: Workspace;
}) {
  const { projectManager, workspaceMode, preferences } = services;
  const { portableMode } = acquisition;
  const { leftPanelTab, setLeftPanelTab } = workspace.leftPanel;
  const { setUserConfirmAction, setUserConfirmProjectName, setShowUserConfirmModal } = workspace.modals;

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
}
