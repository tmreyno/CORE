// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { invoke } from "@/infrastructure/tauri/invoke";
import type { ProjectDbAnnotationRecord, ProjectDbFtsSearchResult } from "./contracts";

// =============================================================================
// Project DB Status Commands
// =============================================================================

export const projectDbCommands = {
  /**
   * True when the active window has an open per-project .ffxdb database.
   */
  isOpen: (): Promise<boolean> => invoke<boolean>("project_db_is_open"),

  rebuildFts: (): Promise<void> => invoke("project_db_rebuild_fts"),

  searchFts: (
    query: string,
    limit?: number,
  ): Promise<ProjectDbFtsSearchResult[]> =>
    invoke<ProjectDbFtsSearchResult[]>("project_db_fts_search", {
      query,
      limit,
    }),

  annotations: {
    insert: (annotation: ProjectDbAnnotationRecord): Promise<void> =>
      invoke("project_db_insert_annotation", { ann: annotation }),

    update: (annotation: ProjectDbAnnotationRecord): Promise<void> =>
      invoke("project_db_update_annotation", { ann: annotation }),

    getForPath: (filePath: string): Promise<ProjectDbAnnotationRecord[]> =>
      invoke<ProjectDbAnnotationRecord[]>(
        "project_db_get_annotations_for_path",
        {
          filePath,
        },
      ),

    getAll: (): Promise<ProjectDbAnnotationRecord[]> =>
      invoke<ProjectDbAnnotationRecord[]>("project_db_get_all_annotations"),

    delete: (id: string): Promise<void> =>
      invoke("project_db_delete_annotation", { id }),
  },
};
