// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { batch } from "solid-js";
import * as native from "@/features/projects/api/native";
import { open } from "@tauri-apps/plugin-dialog";
import { logAuditAction } from "@/utils/telemetry";
import { logger as appLogger } from "@/utils/logger";
import { addRecentProject } from "@/features/settings/components/preferences";
import { isTauri } from "@/utils/platform";
import { restoreSessionClosures, seedDatabaseFromProject } from "../api/useProjectDbRead";
import type { FFXProject, ProjectLoadResult } from "@/types/project";
import { pickBrowserProjectFile } from "./browserProjectFile";
import type {
  ActivityLogger, AutoSaveManager, ProjectIO, ProjectStateSetters, ProjectStateSignals,
} from "./types";

const log = appLogger.scope("ProjectIO");

interface ProjectOpenDependencies {
  signals: ProjectStateSignals;
  setters: ProjectStateSetters;
  logger: ActivityLogger;
  autoSave: Pick<AutoSaveManager, "startAutoSave">;
  startNewSession: () => Promise<void>;
}

/** Load the database before publishing the project to reactive consumers. */
export function createProjectOpener({
  signals, setters, logger, autoSave, startNewSession,
}: ProjectOpenDependencies) {
  let openingProject = false;
  const loadProject: ProjectIO["loadProject"] = async (customPath) => {
    // The app closes and drains the old project before switching. Never
    // replace an active database under outstanding writes or an open picker.
    if (isTauri && (signals.project() || signals.loading() || openingProject)) {
      return { project: null, error: "Finish the current operation and close the active project before opening another." };
    }
    openingProject = true;
    let installed = false;
    log.debug(`loadProject called with customPath=${customPath}`);
    try {
      let loadPath = customPath;

      // If no path provided, show file picker
      if (!loadPath) {
        log.debug("loadProject: No path provided, showing file picker");
        if (!isTauri) {
          const selected = await pickBrowserProjectFile();

          if (!selected) {
            log.debug("loadProject: User cancelled browser file picker");
            return { project: null, error: "Open cancelled" };
          }

          loadPath = selected.path;
          const project = selected.project;
          const browserProjectPath = selected.path;
          log.debug(`loadProject: Browser selected ${loadPath}`);
          setters.setLoading(true);

          batch(() => {
            setters.setProject(project);
            setters.setProjectPath(browserProjectPath);
            setters.setModified(false);
            setters.setError(null);
          });

          await startNewSession();
          autoSave.startAutoSave();
          addRecentProject(loadPath, project.name);
          logger.logActivity('project', 'load', `Project loaded: ${project.name}`, loadPath);

          return {
            project,
            warnings: ["Loaded in browser preview mode; desktop project database features are unavailable."],
          };
        }

        const selected = await open({
          filters: [{ name: "CORE-FFX Project", extensions: ["cffx"] }],
          title: "Open Project",
          multiple: false,
        });

        if (!selected) {
          log.debug("loadProject: User cancelled file picker");
          return { project: null, error: "Open cancelled" };
        }
        loadPath = selected as string;
        log.debug(`loadProject: User selected ${loadPath}`);
      }

      setters.setLoading(true);

      if (!isTauri) {
        const errorMsg = "Browser preview can only open project files through the Open Project file picker.";
        setters.setError(errorMsg);
        return { project: null, error: errorMsg };
      }

      // Load via Tauri
      log.debug(`loadProject: Invoking project_load for ${loadPath}`);
      const tLoad = performance.now();
      const result = await native.projectLoad<ProjectLoadResult>({
        path: loadPath,
      });
      log.info(`loadProject: project_load invoke took ${(performance.now() - tLoad).toFixed(1)}ms`);

      log.debug(`loadProject: Result success=${result.success}, hasProject=${!!result.project}`);
      if (result.success && result.project) {
        // CRITICAL ORDER: Open the project database (.ffxdb) FIRST, before
        // setting project signals. When setProject() fires, reactive effects
        // throughout the app immediately query the DB (collections, menu state,
        // etc.). If the DB isn't open yet, those queries fail and retry with
        // 500ms delays, causing a visible load stall.
        const t1 = performance.now();
        const dbMsg = await native.projectDbOpen({
          cffxPath: loadPath,
          expectedProjectId: result.project.project_id,
          expectedSavedAt: result.project.saved_at,
          expectedGeneration: result.project.custom_data?.annotation_generation ?? "",
        });
        log.info(`loadProject: project_db_open took ${(performance.now() - t1).toFixed(1)}ms — ${dbMsg}`);
        try {
          await restoreSessionClosures(result.project);
          // Finish seeding before new session writes or a second project load
          // can change which database receives the remaining rows.
          await seedDatabaseFromProject(result.project);
        } catch (dbErr) {
          await native.projectDbClose();
          throw dbErr;
        }

        // Now set all project signals in a batch — this ensures reactive effects
        // fire only ONCE (after all 4 signals are set) instead of 4 separate
        // times. The DB is already open, so effects that query it will succeed.
        const t0 = performance.now();
        batch(() => {
          setters.setProject(result.project!);
          setters.setProjectPath(loadPath);
          setters.setModified(false);
          setters.setError(null);
        });
        if (isTauri) {
          native.setProjectMenuState({ hasProject: true }).catch(() => {});
        }
        installed = true;
        log.info(`loadProject: batch signal setters took ${(performance.now() - t0).toFixed(1)}ms`);

        // Start a new session for this user
        const t2 = performance.now();
        await startNewSession();
        log.info(`loadProject: startNewSession took ${(performance.now() - t2).toFixed(1)}ms`);

        // Update current_user on the in-memory project to match the real OS username
        const currentProj = signals.project();
        if (currentProj && currentProj.current_user !== signals.currentUser()) {
          setters.setProject({ ...currentProj, current_user: signals.currentUser() } as FFXProject);
        }

        // Start auto-save
        autoSave.startAutoSave();
        log.debug("loadProject: AutoSave started");

        // Add to recent projects list
        addRecentProject(loadPath, result.project.name);
        log.debug("loadProject: Added to recent projects");

        // Log the load
        logger.logActivity('project', 'load', `Project loaded: ${result.project.name}`, loadPath);

        // Audit log project loaded
        logAuditAction("project_loaded", {
          path: loadPath,
          projectName: result.project.name,
          version: result.project.version,
        });

        log.info(`loadProject: SUCCESS - ${result.project.name}`);
        return { project: result.project, warnings: result.warnings };
      } else {
        const errorMsg = result.error || "Failed to load project";
        log.warn(`loadProject: FAILED - ${errorMsg}`);
        setters.setError(errorMsg);
        return { project: null, error: errorMsg };
      }
    } catch (e) {
      const errorMsg = e instanceof Error ? e.message : String(e);
      const currentProject = signals.project();

      if (installed && currentProject) {
        log.warn(
          `loadProject: post-load setup reported a non-fatal error - ${errorMsg}`,
        );
        setters.setError(null);
        return {
          project: currentProject,
          warnings: [`Post-load setup warning: ${errorMsg}`],
        };
      }

      setters.setError(errorMsg);
      return { project: null, error: errorMsg };
    } finally {
      openingProject = false;
      setters.setLoading(false);
    }
  };
  return { loadProject, isOpening: () => openingProject };
}
