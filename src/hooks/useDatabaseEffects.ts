// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================
// Database synchronization effects
// =============================================================================

import { createEffect } from "solid-js";
import { debounce } from "@solid-primitives/scheduled";
import { logger } from "../utils/logger";
import type { useDatabase } from "./useDatabase";
import type { useFileManager } from "../features/evidence/hooks/useFileManager";

export interface UseDatabaseEffectsOptions {
  db: ReturnType<typeof useDatabase>;
  fileManager: ReturnType<typeof useFileManager>;
  sessionDebounceMs?: number;
  fileSaveDebounceMs?: number;
}

/**
 * Sets up database synchronization effects:
 * - Initializes database session when scan directory changes (debounced)
 * - Saves discovered files to database when they change (batched, debounced)
 */
export function useDatabaseEffects(options: UseDatabaseEffectsOptions): void {
  const {
    db,
    fileManager,
    sessionDebounceMs = 500,
    fileSaveDebounceMs = 1000,
  } = options;

  // Debounced session initialization
  const initSession = debounce((scanDir: string) => {
    db.initSession(scanDir)
      .then(() => logger.debug(`Database session initialized for: ${scanDir}`))
      .catch((e) => logger.warn("Failed to initialize database session:", e));
  }, sessionDebounceMs);

  // Debounced file saving
  const saveFiles = debounce((files: ReturnType<typeof fileManager.discoveredFiles>) => {
    Promise.all(
      files.map((file) =>
        db.saveFile(file).catch((e) =>
          logger.warn(`Failed to save file: ${file.path}`, e)
        )
      )
    ).then(() => {
      logger.debug(`Saved ${files.length} files to database`);
    });
  }, fileSaveDebounceMs);

  // Initialize/update database session when scan directory changes
  // Skip if restoreLastSession() already loaded a session for this path
  createEffect(() => {
    const scanDir = fileManager.scanDir();
    if (scanDir && scanDir.length > 0) {
      const currentSession = db.session();
      if (currentSession && currentSession.root_path === scanDir) {
        logger.debug("Skipping duplicate initSession — session already loaded for:", scanDir);
        return;
      }
      initSession(scanDir);
    }
  });

  // Save discovered files to database when they change
  createEffect(() => {
    const files = fileManager.discoveredFiles();
    const session = db.session();
    if (!session || files.length === 0) return;
    saveFiles(files);
  });
}
