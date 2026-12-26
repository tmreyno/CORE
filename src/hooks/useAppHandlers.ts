// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * useAppHandlers — App-level action handlers extracted from App.tsx
 *
 * Contains:
 *  - handleLocationSelect()  — routes toolbar location selection to the
 *    appropriate scan (evidence vs processed databases)
 *  - handleQuickAction()     — dispatches QuickAction.command strings to
 *    the correct handler calls
 */

import type { Setter } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { ProcessedDatabase } from "../types/processed";
import type { useFileManager } from "../features/evidence/hooks/useFileManager";
import type { useHashManager } from "../features/hashing/hooks/useHashManager";
import type { useProject } from "../features/projects/hooks/useProject";
import type { useProcessedDatabases } from "../features/processed/hooks/useProcessedDatabases";
import type { CenterPaneTabsState } from "../features/workspace/hooks/useCenterPaneTabs";
import type { LeftPanelTab } from "../components";
import type { QuickAction } from "../features/workspace/hooks/useWorkspaceProfiles";
import { dbSync } from "../features/projects/state/useProjectDbSync";
import { logger } from "../utils/logger";
import { isTauri } from "../utils/platform";

const log = logger.scope("AppHandlers");
const BROWSER_PROCESSED_SCAN_MESSAGE =
  "Processed database scanning is available in the desktop app.";

// ---------------------------------------------------------------------------
// Dependency interface
// ---------------------------------------------------------------------------

export interface UseAppHandlersDeps {
  /** Core managers */
  processedDbManager: ReturnType<typeof useProcessedDatabases>;
  fileManager: ReturnType<typeof useFileManager>;
  hashManager: ReturnType<typeof useHashManager>;
  projectManager: ReturnType<typeof useProject>;
  centerPaneTabs: CenterPaneTabsState;
  toast: {
    success: (title: string, message?: string) => void;
    error: (title: string, message?: string) => void;
    info: (title: string, message?: string) => void;
  };

  /** UI state setters */
  setLeftPanelTab: (tab: LeftPanelTab) => void;
  setLeftCollapsed: (value: boolean | ((prev: boolean) => boolean)) => void;
  handleScanEvidence: () => void;
  onBookmarkActive: () => void;
  setShowSearchPanel: Setter<boolean>;
  setShowReportWizard: Setter<boolean>;
  setShowSettingsPanel: Setter<boolean>;
  setShowCommandPalette: Setter<boolean>;
  setShowDedupPanel: Setter<boolean>;
}

// ---------------------------------------------------------------------------
// Return type
// ---------------------------------------------------------------------------

export interface AppHandlers {
  /** Route toolbar location dropdown selection to the correct scan. */
  handleLocationSelect: (path: string, locationId: string) => Promise<void>;
  /** Dispatch a QuickAction command to the matching handler. */
  handleQuickAction: (action: QuickAction) => void;
}

// ---------------------------------------------------------------------------
// Hook implementation
// ---------------------------------------------------------------------------

export function useAppHandlers(deps: UseAppHandlersDeps) {
  const {
    processedDbManager,
    fileManager,
    hashManager,
    projectManager,
    centerPaneTabs,
    toast,
    setLeftPanelTab,
    setLeftCollapsed,
    handleScanEvidence,
    setShowSearchPanel,
    setShowReportWizard,
    setShowSettingsPanel,
    setShowCommandPalette,
    setShowDedupPanel,
  } = deps;

  /**
   * Handle location selection from the toolbar dropdown.
   * Routes to the appropriate scan based on location type:
   * - "evidence" → scan for evidence files (default behavior)
   * - "processed" → scan for processed databases and sync to ffxdb
   * - "documents" → just set the scan directory
   */
  const handleLocationSelect = async (path: string, locationId: string) => {
    if (locationId === "processed") {
      if (!isTauri) {
        toast.error("Scan Unavailable", BROWSER_PROCESSED_SCAN_MESSAGE);
        return;
      }

      // Scan for processed databases and sync to ffxdb
      const projectId = projectManager.project()?.project_id;
      log.info(`Scanning for processed databases at: ${path}`);
      try {
        const results = await invoke<ProcessedDatabase[]>(
          "scan_processed_databases",
          { path, recursive: true }
        );

        if (projectId !== projectManager.project()?.project_id) return;
        if (results.length > 0) {
          // Add to in-memory manager
          await processedDbManager.refreshDatabases(results);
          if (projectId !== projectManager.project()?.project_id) return;
          projectManager.markModified();

          // Sync each to ffxdb
          for (const db of results) {
            dbSync.upsertProcessedDatabase(db);
          }

          // Select the first one if none selected
          if (!processedDbManager.selectedDatabase()) {
            await processedDbManager.selectDatabase(results[0]);
          }

          // Switch to processed tab in left panel
          setLeftPanelTab("processed");

          toast.success(
            "Databases Found",
            `Discovered ${results.length} processed database${results.length !== 1 ? "s" : ""}`
          );
          log.info(`Synced ${results.length} processed databases to ffxdb`);
        } else {
          toast.info("No Databases", "No processed databases found in this directory");
        }
      } catch (err) {
        log.error("Failed to scan for processed databases:", err);
        toast.error("Scan Failed", err instanceof Error ? err.message : String(err));
      }
    } else {
      // Default: set scan dir and scan for evidence files
      fileManager.setScanDir(path);
      handleScanEvidence();
    }
  };

  const project = () => !projectManager.hasProject() ? "Open a project first" : "";
  const evidence = () => project() || (!fileManager.discoveredFiles().length ? "Add evidence first" : "");
  const selection = () => evidence() || (!fileManager.selectedFiles().size ? "Select evidence first" : "");
  const command = (label: string, execute: () => void, reason: () => string = project) => ({
    label, disabled: () => Boolean(reason()),
    run: () => {
      const message = reason();
      if (message) return toast.info(label, message);
      execute();
    },
  });
  const commands = {
    hash_selected: command("Verify selected evidence", () => hashManager.hashSelectedFiles(), selection),
    hash_all: command("Verify all evidence", () => hashManager.hashAllFiles(), evidence),
    verify_hashes: command("Verify evidence", () => fileManager.selectedFiles().size
      ? hashManager.hashSelectedFiles() : hashManager.hashAllFiles(), evidence),
    open_search: command("Search evidence and project records", () => setShowSearchPanel(true)),
    generate_report: command("New report", () => setShowReportWizard(true)),
    export_selected: command("Export files", () => {
      centerPaneTabs.openExportTab();
      setLeftCollapsed(false);
      setLeftPanelTab("drives");
    }),
    bookmark_add: command("Bookmark active file", deps.onBookmarkActive),
    evidence_collection: command("New collection", () => centerPaneTabs.openEvidenceCollection()),
    collection_list: command("Existing collections", () => centerPaneTabs.openEvidenceCollectionList()),
    deduplication: command("File deduplication", () => setShowDedupPanel(true), evidence),
    show_bookmarks: command("Findings", () => setLeftPanelTab("bookmarks")),
    select_all: command("Select all evidence", () => fileManager.setSelectedFiles(new Set(fileManager.discoveredFiles().map(file => file.path))), evidence),
    open_settings: command("Settings", () => setShowSettingsPanel(true), () => ""),
    command_palette: command("Commands", () => setShowCommandPalette(true), () => ""),
  };
  const handleQuickAction = (action: QuickAction) => {
    if (Object.prototype.hasOwnProperty.call(commands, action.command)) commands[action.command as keyof typeof commands].run();
    else toast.info("Action unavailable", action.name);
  };
  return { handleLocationSelect, handleQuickAction, commands };
}
