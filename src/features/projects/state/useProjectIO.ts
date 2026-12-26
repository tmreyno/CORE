// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/** Project controller, session lifetime, creation and shutdown. */
import { batch } from "solid-js";
import * as native from "@/features/projects/api/native";
import { logger as appLogger } from "@/utils/logger";
import { isTauri } from "@/utils/platform";
import { dbSync } from "../api/useProjectDbSync";
import { createEmptyProject, generateId, nowISO, type FFXProject, type ProjectSession } from "@/types/project";
import { createProjectOpener } from "./projectOpen";
import { createProjectSaves } from "./projectSave";
import { getAppVersion } from "./useProjectState";
import type {
  ClearProjectOptions,
  ProjectStateSignals,
  ProjectStateSetters,
  ActivityLogger,
  ProjectIO,
  ProjectCloseResult,
} from "./types";

export { parseBrowserProjectFile, pickBrowserProjectFile } from "./browserProjectFile";
export { uniqueProjectFilePaths } from "./projectSerialization";
export { getAppVersion };

const log = appLogger.scope("ProjectIO");

/**
 * Create project I/O functions
 */
export function createProjectIO(
  signals: ProjectStateSignals,
  setters: ProjectStateSetters,
  markModified: () => void,
  logger: ActivityLogger,
  autoSave: { startAutoSave: () => void; stopAutoSave: () => void }
): ProjectIO {
  /**
   * End the current session
   */
  const endCurrentSession = () => {
    const proj = signals.project();
    const sessionId = signals.currentSessionId();
    if (!proj || !sessionId) return;

    const now = nowISO();
    const sessions = proj.sessions.map(s => {
      if (s.session_id === sessionId && !s.ended_at) {
        const startTime = new Date(s.started_at).getTime();
        const endTime = new Date(now).getTime();
        return {
          ...s,
          ended_at: now,
          duration_seconds: Math.floor((endTime - startTime) / 1000),
        };
      }
      return s;
    });

    setters.setProject({ ...proj, sessions } as FFXProject);
    // Write-through: end session in .ffxdb
    const endedSession = sessions.find(s => s.session_id === sessionId);
    dbSync.endSession(sessionId, endedSession?.summary);

    logger.logActivity('system', 'session_end', `Session ended`, undefined, {
      sessionId,
      durationSeconds: sessions.find(s => s.session_id === sessionId)?.duration_seconds,
    });
    logger.flushActivity();
    setters.setCurrentSessionId(null);
  };

  /**
   * Start a new session
   */
  const startNewSession = async (): Promise<void> => {
    const proj = signals.project();
    if (!proj) return;

    const sessionId = generateId();
    const username = signals.currentUser();
    const appVersion = await getAppVersion();
    const now = nowISO();

    const newSession: ProjectSession = {
      session_id: sessionId,
      user: username,
      started_at: now,
      ended_at: null,
      app_version: appVersion,
    };

    setters.setProject({
      ...proj,
      sessions: [...proj.sessions, newSession],
      current_session_id: sessionId,
    } as FFXProject);
    setters.setCurrentSessionId(sessionId);

    // Write-through: user MUST be created before session (FK: sessions.user → users.username)
    dbSync.upsertUser({
      username,
      firstAccess: now,
      lastAccess: now,
    });
    dbSync.upsertSession({
      sessionId,
      user: username,
      startedAt: now,
      appVersion,
    });

    logger.logActivity('system', 'session_start', `Session started`, undefined, {
      sessionId,
      user: username,
      appVersion,
    });
    markModified();
  };

  /**
   * Check if a project exists for the given root directory
   */
  const checkProjectExists = async (rootPath: string): Promise<string | null> => {
    if (!isTauri) {
      void rootPath;
      return null;
    }

    try {
      return await native.projectCheckExists<string | null>({ rootPath });
    } catch (e) {
      log.warn("Failed to check project:", e);
      return null;
    }
  };

  /**
   * Get the default project path for a root directory
   */
  const getDefaultProjectPath = async (rootPath: string): Promise<string> => {
    if (!isTauri) {
      const trimmed = rootPath.replace(/\/+$/, "");
      const baseName = trimmed.split(/[\\/]/).filter(Boolean).pop() || "CORE-FFX-Project";
      return `${baseName}.cffx`;
    }

    return await native.projectGetDefaultPath({ rootPath });
  };

  /**
   * Create a new project for the given root directory
   */
  const createProject = async (
    rootPath: string,
    projectName?: string,
    ownerName?: string,
    caseNumber?: string,
    caseName?: string,
  ): Promise<FFXProject> => {
    log.debug(`createProject called for rootPath=${rootPath}, name=${projectName}, owner=${ownerName}, case=${caseNumber}`);
    const username = signals.currentUser();
    const appVersion = await getAppVersion();
    const proj = createEmptyProject(rootPath, username, appVersion, projectName, caseNumber, caseName);

    // Set owner_name if provided
    if (ownerName) {
      proj.owner_name = ownerName;
    }

    batch(() => {
      setters.setProject(proj);
      setters.setProjectPath(null); // Not saved yet
      setters.setCurrentSessionId(proj.current_session_id || null);
      setters.setModified(true);
    });
    if (isTauri) {
      native.setProjectMenuState({ hasProject: true }).catch(() => {});
    }
    log.debug(`createProject: Project created, modified=true, name=${proj.name}`);

    // Start auto-save if enabled
    autoSave.startAutoSave();

    return proj;
  };

  const { saveProject, saveProjectAs, isSaving } = createProjectSaves(
    signals, setters, logger, getDefaultProjectPath,
  );
  const { loadProject, isOpening } = createProjectOpener({
    signals, setters, logger, autoSave, startNewSession,
  });

  /**
   * Clear current project
   */
  const clearProject = async (
    options: ClearProjectOptions = {},
  ): Promise<ProjectCloseResult> => {
    const emitProgress = (
      step: "end-session" | "flush-db-sync" | "checkpoint-db" | "close-db" | "clear-state",
      status: "running" | "completed" | "warning" | "failed",
      detail?: string,
    ) => {
      options.onProgress?.({ step, status, detail });
    };

    if (isSaving() || isOpening()) {
      return { success: false, error: "Wait for the current save or open to finish before closing." };
    }
    try {
      autoSave.stopAutoSave();
      // Leave the live session intact if ordinary writes cannot be drained.
      const previous = await dbSync.flushPendingWrites();
      if (previous.timedOut) {
        autoSave.startAutoSave();
        const error = "Database writes are still pending. Retry closing when they finish.";
        emitProgress("flush-db-sync", "failed", error);
        return { success: false, error, flushTimedOut: true };
      }
      emitProgress("end-session", "running", "Finalizing the active examiner session.");
      endCurrentSession();
      emitProgress("end-session", "completed", "Session history captured for the project close.");

      emitProgress("flush-db-sync", "running", "Waiting for pending .ffxdb writes to finish.");
      const flushResult = await dbSync.flushPendingWrites();
      if (flushResult.timedOut) {
        const error = "Session writes are still pending. Retry close to finish the checkpoint.";
        emitProgress("flush-db-sync", "failed", error);
        return { success: false, error, flushTimedOut: true };
      } else {
        emitProgress("flush-db-sync", "completed", "All pending .ffxdb writes completed.");
      }

      emitProgress("checkpoint-db", "running", "Checkpointing the project database WAL.");
      if (!isTauri) {
        emitProgress("checkpoint-db", "completed", "Project database checkpoint skipped in browser preview.");
      } else {
        try {
          await native.projectDbWalCheckpoint();
          emitProgress("checkpoint-db", "completed", "Project database checkpoint completed.");
        } catch (err) {
          emitProgress(
            "checkpoint-db",
            "warning",
            err instanceof Error ? err.message : String(err),
          );
        }
      }

      emitProgress("close-db", "running", "Closing the project database connection.");
      if (!isTauri) {
        emitProgress("close-db", "completed", "Project database close skipped in browser preview.");
      } else {
        try {
          await native.projectDbClose();
          emitProgress("close-db", "completed", "Project database closed.");
        } catch (err) {
          const error = err instanceof Error ? err.message : String(err);
          emitProgress("close-db", "failed", error);
          return { success: false, error };
        }
      }

      emitProgress("clear-state", "running", "Clearing in-memory project state and UI bindings.");
      batch(() => {
        setters.setProject(null);
        setters.setProjectPath(null);
        setters.setModified(false);
        setters.setError(null);
        setters.setCurrentSessionId(null);
      });
      if (isTauri) {
        await native.setProjectMenuState({ hasProject: false }).catch(() => {});
      }
      emitProgress("clear-state", "completed", "Project state cleared.");

      return {
        success: true,
        flushTimedOut: flushResult.timedOut,
      };
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : String(err);
      emitProgress("clear-state", "failed", errorMsg);
      return {
        success: false,
        error: errorMsg,
      };
    }
  };

  return {
    checkProjectExists,
    getDefaultProjectPath,
    createProject,
    saveProject,
    saveProjectAs,
    loadProject,
    clearProject,
  };
}
