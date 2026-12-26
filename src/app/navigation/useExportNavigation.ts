// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { batch } from "solid-js";
import type { DiscoveredFile } from "@/types";
import { getBasename } from "@/utils/pathUtils";
import { getContainerType } from "@/constants/ui";
import type { AcquisitionSessionWriter } from "@/features/acquisition/hooks/useAcquisitionRunner";
import type { AcquisitionState } from "@/app/useAcquisitionState";
import type { ReviewTabs } from "@/app/navigation/useReviewTabs";
import type { Workspace } from "@/app/layout/useWorkspace";
import type { AppServices } from "@/app/useAppServices";

export function useExportNavigation({ services, workspace, acquisition, tabs }: {
  acquisition: AcquisitionState;
  tabs: ReviewTabs;
  workspace: Workspace;
  services: AppServices;
}) {
  const {
    setPendingDriveSources, setPendingExportMode, setPendingDestination, setPendingRemoveSources,
    sessionManager, setShowAcquireSessionDialog,
  } = acquisition;
  const { centerPaneTabs } = tabs;
  const { setOverview, setReportsVisible, showPanel } = workspace;
  const { fileManager, toast } = services;

  /** Handler: drives panel requests sources be added to the export panel */
  const handleExportSources = (paths: string[], mode?: import("@/features/export/hooks/types").ExportMode, destination?: string) => {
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
  const handleCreateSession = async (opts: import("@/features/acquisition/hooks/useAcquisitionSession").CreateSessionOpts) => {
    if (!sessionManager) return;
    try {
      await sessionManager.create(opts);
      setShowAcquireSessionDialog(false);
      toast.success("Session Created", `Case: ${opts.caseNumber}`);
    } catch (e) {
      toast.error("Failed to Create Session", String(e));
    }
  };

  return {
    openGuide, handleCreateSession, registerAcquisitionOutput, acquireSessionWriter,
    handleExportSources, handleSourceAdd, handleSourceRemove,
  };
}

export type ExportNavigation = ReturnType<typeof useExportNavigation>;
