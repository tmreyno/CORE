// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { Activity } from "../../types/activity";
import type { ExportMode } from "../../hooks/export/types";
import type { Accessor } from "solid-js";
import type { SystemStats } from "@/features/evidence/hooks/useFileManager";

/** Export panel props */
export interface ExportPanelProps {
  /** Pre-selected source files (optional) */
  initialSources?: string[];
  /** Pre-fill examiner name from project owner (optional) */
  initialExaminerName?: string;
  /** Case number for evidence collection records (optional) */
  caseNumber?: string;
  /** Project name for auto-generating evidence filenames (optional) */
  projectName?: string;
  /** Pre-collected system stats from Identify phase (avoids redundant fetches) */
  systemStats?: SystemStats | null;
  /** Initial export mode (physical/logical/native/tools). Defaults to "native". */
  initialMode?: ExportMode;
  /** Default destination directory from project locations (optional) */
  initialDestination?: string;
  /** Callback when export completes */
  onComplete?: (destination: string) => void;
  /** Callback when panel is closed */
  onClose?: () => void;
  /** Callback when an activity is created */
  onActivityCreate?: (activity: Activity) => void;
  /** Callback when an activity is updated */
  onActivityUpdate?: (id: string, updates: Partial<Activity>) => void;
  /** Reactive signal of sources to add from the Drives panel */
  pendingDriveSources?: Accessor<string[]>;
  /** Reactive signal of export mode to switch to (from Drives panel context menu) */
  pendingExportMode?: Accessor<ExportMode | null>;
  /** Reactive signal of destination path from the Drives panel */
  pendingDestination?: Accessor<string>;
  /** Called after pending sources/mode have been consumed */
  onPendingSourcesConsumed?: () => void;
  /** Reactive signal of source paths to remove (bidirectional sync with drive panel) */
  pendingRemoveSources?: Accessor<string[]>;
  /** Called after pending removals have been consumed */
  onPendingRemoveConsumed?: () => void;
  /** Active triage activity (survives panel remount — from App-level activities) */
  activeTriageActivity?: Accessor<Activity | undefined>;
  /** When true, hides the triage mode tab because the host flow already has a dedicated triage route */
  hideTriageMode?: boolean;
}
