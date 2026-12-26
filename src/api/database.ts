// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { invoke } from "@/infrastructure/tauri/invoke";
import type { FileRecord, HashRecord, VerificationRecord } from "./contracts";

// =============================================================================
// Database Commands
// =============================================================================

export const databaseCommands = {
  /**
   * Insert or update a file record
   */
  upsertFile: (file: FileRecord): Promise<void> =>
    invoke("db_upsert_file", { file }),

  /**
   * Insert a hash record
   */
  insertHash: (hash: HashRecord): Promise<void> =>
    invoke("db_insert_hash", { hash }),

  /**
   * Insert a verification record
   */
  insertVerification: (verification: VerificationRecord): Promise<void> =>
    invoke("db_insert_verification", { verification }),

  /**
   * Save open tabs to session
   */
  saveOpenTabs: (sessionId: string, tabs: string[]): Promise<void> =>
    invoke("db_save_open_tabs", { sessionId, tabs }),

  /**
   * Set a setting value
   */
  setSetting: (key: string, value: string): Promise<void> =>
    invoke("db_set_setting", { key, value }),
};

// =============================================================================
// System Commands
// =============================================================================

export const systemCommands = {
  /**
   * Open path in system file manager
   */
  openPath: (path: string): Promise<void> =>
    invoke("plugin:opener|open_path", { path }),
};
