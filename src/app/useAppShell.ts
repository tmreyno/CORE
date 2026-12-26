// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { useAppServices } from "@/app/useAppServices";
import { useWorkspace } from "@/app/layout/useWorkspace";
import { useProjectCloseModal } from "@/app/lifecycle/useProjectCloseModal";
import { useAcquisitionState } from "@/app/useAcquisitionState";
import { useReviewTabs } from "@/app/navigation/useReviewTabs";
import { useExportNavigation } from "@/app/navigation/useExportNavigation";
import { useAppStatus } from "@/app/layout/useAppStatus";
import { useViewerActions } from "@/app/navigation/useViewerActions";
import { useProjectWorkflow } from "@/app/lifecycle/useProjectWorkflow";
import { useInvestigation } from "@/app/navigation/useInvestigation";
import { useShortcuts } from "@/app/menus/useShortcuts";
import { useWindowLifecycle } from "@/app/lifecycle/useWindowLifecycle";
import { useNativeMenu } from "@/app/menus/useNativeMenu";
import { useWorkspaceEffects } from "@/app/lifecycle/useWorkspaceEffects";
import { useDetailPanel } from "@/app/layout/useDetailPanel";

/** Create once per window under the router providers. Order matters for Solid effects. */
export function useAppShell() {
  const services = useAppServices();
  const workspace = useWorkspace({ services, reviewChanged: () => projects.reviewChanged() });
  const closeUi = useProjectCloseModal();
  const acquisition = useAcquisitionState({ services, workspace });
  const tabs = useReviewTabs({ services, workspace, reviewChanged: () => projects.reviewChanged() });
  const sources = useExportNavigation({ services, workspace, acquisition, tabs });
  const progress = useAppStatus({ services, workspace, acquisition });
  const viewer = useViewerActions({
    services, workspace, acquisition, tabs, openReviewFile: (entry, focus) => navigation.openReviewFile(entry, focus),
    addSources: paths => projects.addSources(paths),
  });
  const projects = useProjectWorkflow({ services, workspace, closeUi, acquisition, tabs, progress, viewer });
  const navigation = useInvestigation({ services, workspace, tabs, viewer, projects });
  const shortcuts = useShortcuts({ services, workspace, acquisition, tabs, sources, projects, navigation });
  const lifecycle = useWindowLifecycle({ services, workspace, viewer, projects });
  useNativeMenu({ services, workspace, tabs, sources, viewer, projects, navigation });
  useWorkspaceEffects({ services, workspace, acquisition });
  const detail = useDetailPanel({ services, workspace, tabs, progress, viewer, navigation });

  return {
    services, workspace, closeUi, acquisition, tabs, sources, progress, viewer, projects, navigation,
    shortcuts, lifecycle, detail,
  };
}

export type AppShellState = ReturnType<typeof useAppShell>;
