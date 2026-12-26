// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { Component, Accessor } from "solid-js";
import type { FFXProject } from "../../types/project";
import type { DiscoveredFile } from "../../types";
import type { FileHashInfo } from "../../hooks";

export interface ProjectDashboardProps {
  modified?: boolean;
  project: Accessor<FFXProject | null>;
  discoveredFiles: Accessor<DiscoveredFile[]>;
  fileHashMap: Accessor<Map<string, FileHashInfo>>;
  bookmarkCount: Accessor<number>;
  noteCount: Accessor<number>;
  onSearch?: () => void;
  health?: import("solid-js").JSX.Element;
  indexStatus?: Accessor<string | undefined>;
  verificationErrors?: Accessor<ReadonlyMap<string, { error: string }>>;
  fileInfoMap?: Accessor<ReadonlyMap<string, import("../../types").ContainerInfo>>;
  fileStatusMap?: Accessor<ReadonlyMap<string, { status: string; error?: string }>>;
  onReview?: (file: DiscoveredFile) => void;
  canBrowseEvidence?: boolean;
  onOpenNotes?: () => void;
  onNavigateTab?: (tab: "evidence" | "activity" | "bookmarks") => void;
  /** Open the export panel tab */
  onExport?: () => void;
  /** Open the report wizard */
  onReport?: () => void;
  /** Open a saved project from the dashboard empty state */
  onOpenProject?: () => void;
  /** Start a new project from the dashboard empty state */
  onNewProject?: () => void;
}

export interface StatCardProps {
  icon: Component<{ class?: string }>;
  label: string;
  value: number | string;
  onClick?: () => void;
  accent?: boolean;
}
