// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * Shared hash system type definitions and constants.
 *
 * This local file remains as a compatibility wrapper so existing CORE-FFX
 * imports do not change while the implementation lives in @core-suite/types.
 */

import type { FileHashInfo as SharedFileHashInfo } from "@core-suite/types/hash";
export * from "@core-suite/types/hash";

export interface FileHashInfo extends SharedFileHashInfo {
  /** Session-only marker. A fresh computation replaces the whole record. */
  fromProjectCache?: boolean;
}
