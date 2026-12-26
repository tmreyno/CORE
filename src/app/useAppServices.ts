// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import {
  useFileManager, useHashManager, useDatabase, useProject, useProcessedDatabases, useHistoryContext,
  usePreferenceEffects, useLoadingState, useSearchIndex, useWorkspaceMode,
} from "@/hooks";
import { useToast } from "@/components";
import { useWorkspaceProfiles } from "@/features/workspace/hooks/useWorkspaceProfiles";
import { createPreferences } from "@/features/settings/components/preferences";
import { createThemeActions } from "@/features/settings/hooks/useTheme";
import { isAcquireEdition } from "@/utils/edition";
import { restoreZoom } from "@/utils/zoom";
import { log } from "@/app/appLog";

export function useAppServices() {
  const t0 = performance.now();
  log.info(`App component initializing (edition: ${isAcquireEdition() ? "Acquire" : "Full"})`);

  // ===========================================================================
  // Core Services & Hooks
  // ===========================================================================
  const toast = useToast();
  const history = useHistoryContext();
  const preferences = createPreferences();
  log.debug(`Core providers ready: toast, history, preferences (+${(performance.now() - t0).toFixed(1)}ms)`);

  const db = useDatabase();
  const fileManager = useFileManager();
  const hashManager = useHashManager(fileManager, () => {
    if (projectManager.hasProject()) projectManager.markModified();
  });
  log.debug(`Data hooks ready: db, fileManager, hashManager (+${(performance.now() - t0).toFixed(1)}ms)`);

  const projectManager = useProject();
  const processedDbManager = useProcessedDatabases();
  const workspaceProfiles = useWorkspaceProfiles();
  const workspaceMode = useWorkspaceMode();
  const globalLoading = useLoadingState();
  log.debug(`Project hooks ready: projectManager, processedDbManager, workspaceProfiles, workspaceMode, globalLoading (+${(performance.now() - t0).toFixed(1)}ms)`);

  // Search index lifecycle (Tantivy full-text search)
  const searchIndex = useSearchIndex({
    hasProject: () => !!projectManager.hasProject(),
    projectPath: () => projectManager.projectPath(),
    projectId: () => projectManager.project()?.project_id,
    discoveredFilePaths: () => fileManager.discoveredFiles().map(f => f.path),
    scanningEvidence: fileManager.scanningEvidence,
    scanSucceeded: () => fileManager.statusKind() === "ok",
  });
  log.debug(`Search index hook initialized (+${(performance.now() - t0).toFixed(1)}ms)`);

  // Theme actions (uses preferences as single source of truth)
  const themeActions = createThemeActions(
    () => preferences.preferences().theme,
    (theme) => preferences.updatePreference("theme", theme)
  );

  // Apply preferences to UI (font size, etc.)
  usePreferenceEffects(preferences.preferences);
  log.debug(`Theme & preference effects applied (+${(performance.now() - t0).toFixed(1)}ms)`);

  // Restore zoom level from localStorage
  restoreZoom();

  return {
    t0, projectManager, fileManager, toast, hashManager, searchIndex, processedDbManager, globalLoading,
    history, themeActions, db, workspaceProfiles, preferences, workspaceMode,
  };
}

export type AppServices = ReturnType<typeof useAppServices>;
