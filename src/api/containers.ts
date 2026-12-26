// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { invoke } from "@/infrastructure/tauri/invoke";
import type { LazyLoadResult, ContainerSummary, LazyLoadConfig } from "../types/lazy-loading";

// =============================================================================
// Container Commands
// =============================================================================

export const containerCommands = {
  /**
   * Get container summary (entry count, type, lazy loading recommendation)
   */
  getSummary: (path: string): Promise<ContainerSummary> =>
    invoke<ContainerSummary>("container_get_summary", { path }),

  /**
   * Get root-level children of a container (V2 API - fast, cached)
   */
  getRootChildren: (path: string): Promise<LazyLoadResult> =>
    invoke<LazyLoadResult>("container_get_root_children_v2", {
      containerPath: path,
    }),

  /**
   * Get children at a specific address (V2 API - fast, cached)
   * Use entry.first_child_addr to get children of a directory
   */
  getChildrenAtAddr: (
    path: string,
    addr: number,
    parentPath: string,
  ): Promise<LazyLoadResult> =>
    invoke<LazyLoadResult>("container_get_children_at_addr_v2", {
      containerPath: path,
      addr,
      parentPath,
    }),

  /**
   * Get lazy load settings
   */
  getSettings: (): Promise<LazyLoadConfig> =>
    invoke<LazyLoadConfig>("get_lazy_load_settings"),

  /**
   * Update lazy load settings
   */
  updateSettings: (config: Partial<LazyLoadConfig>): Promise<void> =>
    invoke("update_lazy_load_settings", { config }),
};
