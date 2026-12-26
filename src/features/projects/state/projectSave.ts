// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { batch } from "solid-js";
import * as native from "@/features/projects/api/native";
import { save } from "@tauri-apps/plugin-dialog";
import { logAuditAction } from "@/utils/telemetry";
import { logger as appLogger } from "@/utils/logger";
import { addRecentProject } from "@/features/settings/components/preferences";
import { getBasename } from "@/utils/pathUtils";
import { isTauri } from "@/utils/platform";
import { dbSync } from "../api/useProjectDbSync";
import { beginAnnotationSave, endAnnotationSave } from "../api/annotationRecovery";
import { generateId, PROJECT_FILE_VERSION, type FFXProject, type ProjectSaveResult } from "@/types/project";
import { buildProjectFromState } from "./projectSerialization";
import type {
  ActivityLogger, BuildProjectOptions, ProjectIO, ProjectStateSetters, ProjectStateSignals,
} from "./types";

const log = appLogger.scope("ProjectIO");

/** Each project controller has its own in-flight save guard. */
export function createProjectSaves(
  signals: ProjectStateSignals,
  setters: ProjectStateSetters,
  logger: ActivityLogger,
  getDefaultProjectPath: ProjectIO["getDefaultProjectPath"],
): Pick<ProjectIO, "saveProject" | "saveProjectAs"> & { isSaving: () => boolean } {
  let saveInProgress = false;

  /**
   * Save current project state
   */
  const saveProject = async (
    options: BuildProjectOptions,
    customPath?: string
  ): Promise<ProjectSaveResult> => {
    log.debug(`saveProject called with customPath=${customPath}, rootPath=${options.rootPath}`);
    if (saveInProgress) {
      return { success: false, error: "A project save is already in progress." };
    }
    saveInProgress = true;
    const sourcePath = signals.projectPath();
    const session = signals.currentSessionId();
    const id = signals.project()?.project_id;
    const sameOwner = () => signals.projectPath() === sourcePath &&
      signals.currentSessionId() === session && signals.project()?.project_id === id;
    let annotationSave = false;
    let snapshot: FFXProject | null = null;
    let installed = false;
    try {
      logger.flushActivity();
      snapshot = signals.project();
      setters.setLoading(true);

      // Build project from current state
      const proj = await buildProjectFromState(signals, options);
      log.debug(`saveProject: Built project name=${proj.name}, version=${proj.version}`);

      // Sanitize null fields that Rust expects as non-optional (bool, u32, etc.)
      // Serde treats explicit JSON null differently from missing keys —
      // missing keys fall back to #[serde(default)], but null causes a type error.
      // Removing the key lets serde use its default.
      const sanitizeNullFields = (obj: Record<string, unknown>, path = ''): void => {
        for (const [key, value] of Object.entries(obj)) {
          const currentPath = path ? `${path}.${key}` : key;
          if (value === null) {
            // Known numeric keys that Rust expects as u32/u64 (non-optional)
            const numericKeys = ['version', 'order', 'activity_log_limit', 'size', 'segment_count',
                                'file_count', 'total_size', 'duration_seconds', 'result_count',
                                'left_panel_width', 'right_panel_width', 'width', 'height', 'font_size',
                                'auto_save_interval', 'max_recent_items'];
            // Known boolean keys that Rust expects as bool (non-optional)
            const booleanKeys = ['auto_save', 'verify_hashes_on_load', 'track_activity',
                                'left_panel_collapsed', 'right_panel_collapsed', 'expanded',
                                'show_hidden_files', 'confirm_on_close', 'valid', 'verified',
                                'is_regex', 'case_sensitive', 'auto_discovered',
                                'load_stored_hashes', 'recursive', 'success'];
            if (numericKeys.some(k => key.includes(k) || key === k)) {
              log.warn(`Null numeric field at ${currentPath}, removing from object`);
              delete obj[key];
            } else if (booleanKeys.some(k => key === k)) {
              log.warn(`Null boolean field at ${currentPath}, removing from object`);
              delete obj[key];
            }
          } else if (value && typeof value === 'object' && !Array.isArray(value)) {
            sanitizeNullFields(value as Record<string, unknown>, currentPath);
          } else if (Array.isArray(value)) {
            value.forEach((item, idx) => {
              if (item && typeof item === 'object') {
                sanitizeNullFields(item as Record<string, unknown>, `${currentPath}[${idx}]`);
              }
            });
          }
        }
      };

      // Sanitize the project object
      sanitizeNullFields(proj as unknown as Record<string, unknown>);

      // Validate critical fields before sending to backend
      if (typeof proj.version !== 'number' || proj.version === null || proj.version === undefined) {
        log.error("Invalid project version:", proj.version, "Resetting to", PROJECT_FILE_VERSION);
        proj.version = PROJECT_FILE_VERSION;
      }
      if (!proj.project_id) {
        proj.project_id = generateId();
      }
      if (!proj.root_path) {
        return { success: false, error: "No root path specified" };
      }

      if (!isTauri) {
        const errorMsg = "Project saving is available in the desktop app. Browser preview can load .cffx files but cannot write them back to disk.";
        setters.setError(errorMsg);
        return { success: false, error: errorMsg };
      }

      // Deep check for nulls in numeric fields - log any found
      const findNullNumericFields = (obj: unknown, path = ''): string[] => {
        const nullPaths: string[] = [];
        if (obj === null) return [path];
        if (typeof obj !== 'object' || obj === null) return [];

        for (const [key, value] of Object.entries(obj as Record<string, unknown>)) {
          const currentPath = path ? `${path}.${key}` : key;
          if (value === null) {
            nullPaths.push(currentPath);
          } else if (typeof value === 'object') {
            if (Array.isArray(value)) {
              value.forEach((item, idx) => {
                nullPaths.push(...findNullNumericFields(item, `${currentPath}[${idx}]`));
              });
            } else {
              nullPaths.push(...findNullNumericFields(value, currentPath));
            }
          }
        }
        return nullPaths;
      };

      const nullFields = findNullNumericFields(proj);
      if (nullFields.length > 0 && import.meta.env.DEV) {
        // Debug only - these nulls are expected for optional fields
        log.debug(`Optional null fields: ${nullFields.length}`);
      }

      // Determine save path - always show dialog unless customPath provided
      let savePath = customPath;

      if (!savePath) {
        // Use existing project path as default, or generate one from root
        const existingPath = signals.projectPath();
        const defaultPath = existingPath || await getDefaultProjectPath(options.rootPath);

        const selected = await save({
          defaultPath,
          filters: [{ name: "CORE-FFX Project", extensions: ["cffx"] }],
          title: "Save Project",
        });

        if (!selected) {
          log.debug("saveProject: User cancelled save dialog");
          return { success: false, error: "Save cancelled" };
        }
        savePath = selected;
        log.debug(`saveProject: User selected save path: ${savePath}`);
      }

      // A new filename also changes the companion DB. Drain outstanding
      // writes before the backend takes the snapshot and switches this window.
      const copying = sourcePath && sourcePath !== savePath;
      if (copying) {
        const pending = await dbSync.flushPendingWrites();
        if (pending.timedOut) {
          throw new Error("Database writes are still pending. Retry Save As when they finish.");
        }
        proj.db_path = getBasename(savePath).replace(/\.cffx$/i, ".ffxdb");
      }
      if (!sameOwner() || signals.project() !== snapshot) {
        throw new Error("The active project changed while saving. Retry with the current project.");
      }

      log.debug(`saveProject: Invoking project_save for ${savePath}`);
      beginAnnotationSave(proj);
      annotationSave = true;
      const result = await native.saveProject<ProjectSaveResult>(proj, savePath, copying ? sourcePath : null);

      log.debug(`saveProject: Result success=${result.success}, path=${result.path}`);
      if (!sameOwner()) {
        return { success: false, error: "The active session changed while saving. Check the original destination." };
      }
      if (result.success) {
        const savedPath = result.path || savePath;
        if (!sourcePath) {
          // The first save creates the JSON snapshot. Open its sibling DB
          // before publishing the save event so this window can persist it.
          // Save As already switches the database in the native command.
          try {
            await native.projectDbOpen({
              cffxPath: savedPath, expectedProjectId: proj.project_id,
              expectedGeneration: proj.custom_data?.annotation_generation,
            });
          } catch (err) {
            const error = `Project file written, but the project database could not be opened: ${String(err)}`;
            if (sameOwner()) setters.setError(error);
            return { success: false, path: savedPath, error };
          }
        }
        if (!sameOwner()) {
          return { success: false, path: savedPath, error: "Session changed while opening the saved case." };
        }
        // The on-disk generation advanced, but concurrent edits still need saving.
        const latest = signals.project();
        const edited = latest !== snapshot;
        batch(() => {
          setters.setProject(edited && latest ? {
            ...latest, db_path: proj.db_path, saved_at: proj.saved_at,
            custom_data: { ...latest.custom_data, annotation_generation: proj.custom_data?.annotation_generation },
          } : proj);
          setters.setProjectPath(savedPath);
          setters.setModified(edited);
          setters.setError(null);
          setters.setLastAutoSave(new Date());
        });
        installed = true;
        // A first save and Save As both create a new destination for Resume.
        if (savedPath !== sourcePath) addRecentProject(savedPath, proj.name);
        if (edited) {
          const error = "A snapshot was written. Save again to include changes made during the save.";
          setters.setError(error);
          return { success: false, path: savedPath, error };
        }

        // Log the save
        logger.logActivity('project', 'save', `Project saved to ${savedPath}`, savedPath);

        // Audit log project saved
        logAuditAction("project_saved", {
          path: savePath,
          projectName: proj.name,
          version: proj.version,
        });

        // Checkpoint WAL to flush .ffxdb data to main file (best-effort)
        // This ensures the .ffxdb is self-contained (no data only in WAL)
        // which is critical for external volumes and project portability.
        native.projectDbWalCheckpoint().catch((e) => {
          log.debug(`WAL checkpoint after save (non-fatal): ${e}`);
        });

        log.info(`saveProject: SUCCESS - saved to ${result.path}`);
      } else {
        log.warn(`saveProject: FAILED - ${result.error}`);
        setters.setError(result.error || "Failed to save project");
      }

      return result;
    } catch (e) {
      const errorMsg = e instanceof Error ? e.message : String(e);
      log.error(`saveProject: EXCEPTION - ${errorMsg}`);
      if (sameOwner()) setters.setError(errorMsg);
      return { success: false, error: errorMsg };
    } finally {
      if (annotationSave) endAnnotationSave();
      saveInProgress = false;
      // markModified is suppressed during I/O. If no snapshot was installed,
      // retain edits made during the failed write, but only in its original case.
      if (installed ? signals.currentSessionId() === session : sameOwner()) {
        if (!installed && snapshot && signals.project() !== snapshot) setters.setModified(true);
        setters.setLoading(false);
      }
    }
  };

  /**
   * Save project to a new location (Save As)
   */
  const saveProjectAs = async (options: BuildProjectOptions): Promise<ProjectSaveResult> => {
    if (!isTauri) {
      return {
        success: false,
        error: "Project Save As is available in the desktop app.",
      };
    }

    const defaultPath = await getDefaultProjectPath(options.rootPath);
    const selected = await save({
      defaultPath,
      filters: [{ name: "CORE-FFX Project", extensions: ["cffx"] }],
      title: "Save Project As",
    });

    if (!selected) {
      return { success: false, error: "Save cancelled" };
    }

    return saveProject(options, selected);
  };

  return { saveProject, saveProjectAs, isSaving: () => saveInProgress };
}
