// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { JSX } from "solid-js";
import type { SystemStats } from "../../hooks";

/** Autosave status for project persistence */
export type AutoSaveStatus = "idle" | "saving" | "saved" | "modified" | "error";

/** Progress item for background tasks */
export interface ProgressItem {
  id: string;
  label: string;
  progress: number; // 0-100
  indeterminate?: boolean;
  onStopPending?: () => void;
  controlError?: string;
  onCancel?: () => void;
  cancelTitle?: string; // e.g. "Pause" or "Resume" — defaults to "Cancel"
  isPausable?: boolean; // When true, shows pause/play icon instead of X
  isPaused?: boolean; // When true, shows play icon (resume)
  onClick?: () => void; // Click to navigate to the task
}

/** Quick action button */
export interface QuickAction {
  icon: JSX.Element;
  label: string;
  onClick: () => void;
}

/** StatusBar props */
export interface StatusBarProps {
  statusKind: "idle" | "working" | "ok" | "error";
  statusMessage: string;
  discoveredCount: number;
  totalSize: number;
  selectedCount: number;
  systemStats: SystemStats | null;
  progressItems?: ProgressItem[];
  quickActions?: QuickAction[];
  autoSaveStatus?: AutoSaveStatus;
  autoSaveEnabled?: boolean;
  lastAutoSave?: Date | null;
  onSaveNow?: () => void;
  onAutoSaveToggle?: () => void;
  activityCount?: number;
  bookmarkCount?: number;
  noteCount?: number;
  onEvidenceClick?: () => void;
  onBookmarkClick?: () => void;
  onNoteClick?: () => void;
  onActivityClick?: () => void;
  onPerformanceClick?: () => void;
}
