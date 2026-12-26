// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal, createEffect, createMemo, on } from "solid-js";
import { useActivityManager } from "@/hooks";
import { isAcquireEdition } from "@/utils/edition";
import type { AcquireView } from "@/features/acquisition/components/AcquireLayout";
import { usePortableMode } from "@/app/hooks/usePortableMode";
import { useAcquisitionSession } from "@/features/acquisition/hooks/useAcquisitionSession";
import type { AppServices } from "@/app/useAppServices";
import { log } from "@/app/appLog";
import type { Workspace } from "@/app/layout/useWorkspace";

export function useAcquisitionState({ services, workspace }: {
  services: AppServices;
  workspace: Workspace;
}) {
  const { projectManager, t0 } = services;
  const { showPanel } = workspace;

  // Acquire edition state
  const [acquireView, setAcquireView] = createSignal<AcquireView>("dashboard");
  const [acquireExportMode, setAcquireExportMode] = createSignal<import("@/features/export/hooks/types").ExportMode>("physical");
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
  const [pendingExportMode, setPendingExportMode] = createSignal<import("@/features/export/hooks/types").ExportMode | null>(null);
  const [pendingDestination, setPendingDestination] = createSignal<string>("");
  const [pendingRemoveSources, setPendingRemoveSources] = createSignal<string[]>([]);

  // Activity Tracking — lifecycle managed by useActivityManager hook
  const activityManager = useActivityManager();
  const { activities, setActivities } = activityManager;

  // Derived: active triage activity (survives view changes for TriageMode fallback)
  const activeTriageActivity = createMemo(() =>
    activities().find(a => a.type === "triage" && (a.status === "running" || a.status === "pending"))
  );

  return {
    setPendingDriveSources, setPendingExportMode, setPendingDestination, setPendingRemoveSources,
    sessionManager, setShowAcquireSessionDialog, activities, setAcquireExportMode, setAcquireView,
    acquireView, isAcquireBrowse, portableMode, showAcquireSessionDialog, acquireHasProject,
    setActivities, acquireExportMode, activeTriageActivity, pendingDriveSources, pendingExportMode,
    pendingDestination, pendingRemoveSources, activityManager,
  };
}

export type AcquisitionState = ReturnType<typeof useAcquisitionState>;
