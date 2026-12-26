// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Component, Show, For, createMemo, type Accessor } from "solid-js";
import { HiOutlineExclamationTriangle, HiOutlineCheckCircle, HiOutlineStopCircle } from "../icons";
import type { DiscoveredFile, ContainerInfo } from "../../types";
import type { AcquisitionTask, AcquisitionPhase } from "../../hooks/acquire/types";
import { ACQUISITION_PRIORITY } from "../../hooks/acquire/types";
import { TaskCard } from "./TaskCard";

// =============================================================================
// Process Phase
// =============================================================================

interface ProcessPhaseProps {
  tasks: Accessor<AcquisitionTask[]>;
  phase: Accessor<AcquisitionPhase>;
  currentTaskId: Accessor<string | null>;
  onCancel: () => Promise<void>;
  onToggleCollection: (id: string) => void;
  onReset: () => void;
  completedCount: Accessor<number>;
  failedCount: Accessor<number>;
  totalTasks: Accessor<number>;
  caseNumber?: Accessor<string | undefined>;
  projectName?: Accessor<string | undefined>;
  examinerName?: Accessor<string | undefined>;
  discoveredFiles?: Accessor<DiscoveredFile[]>;
  fileInfoMap?: Accessor<Map<string, ContainerInfo>>;
}

export const ProcessPhase: Component<ProcessPhaseProps> = (p) => {
  const isRunning = () => p.phase() === "running";
  const isComplete = () => p.phase() === "complete";

  // Sort tasks by priority for display
  const sortedTasks = createMemo(() =>
    [...p.tasks()].sort(
      (a, b) => ACQUISITION_PRIORITY[a.type] - ACQUISITION_PRIORITY[b.type],
    ),
  );

  return (
    <div class="flex flex-col gap-2 p-2.5">
      {/* Header */}
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-1.5">
          <Show when={isRunning()}>
            <div class="w-1.5 h-1.5 rounded-full bg-accent animate-pulse-slow" />
            <span class="text-xs font-semibold text-txt">Acquiring...</span>
          </Show>
          <Show when={isComplete()}>
            <Show when={p.completedCount() === p.totalTasks()} fallback={<HiOutlineExclamationTriangle class="w-4 h-4 text-warning" />}>
              <HiOutlineCheckCircle class="w-4 h-4 text-success" />
            </Show>
            <span class="text-xs font-semibold text-txt">
              Finished — {p.completedCount()}/{p.totalTasks()} succeeded
            </span>
          </Show>
        </div>
        <div class="flex items-center gap-1.5">
          <Show when={isRunning()}>
            <button
              class="btn-sm text-error gap-1"
              onClick={() => p.onCancel()}
            >
              <HiOutlineStopCircle class="w-4 h-4" />
              Cancel
            </button>
          </Show>
          <Show when={isComplete()}>
            <button class="btn-sm gap-1" onClick={p.onReset}>
              New Acquisition
            </button>
          </Show>
        </div>
      </div>

      {/* Overall progress */}
      <Show when={isRunning()}>
        <div class="h-1 bg-bg-secondary rounded-full overflow-hidden mx-2.5">
          <div
            class="h-full bg-accent rounded-full transition-all"
            style={{
              width: `${(p.completedCount() / Math.max(p.totalTasks(), 1)) * 100}%`,
            }}
          />
        </div>
      </Show>

      {/* Task list */}
      <div class="flex flex-col gap-1.5">
        <For each={sortedTasks()}>
          {(task) => (
            <TaskCard
              task={task}
              isCurrent={p.currentTaskId() === task.id}
              onToggleCollection={() => p.onToggleCollection(task.id)}
              caseNumber={p.caseNumber}
              projectName={p.projectName}
              examinerName={p.examinerName}
              discoveredFiles={p.discoveredFiles}
              fileInfoMap={p.fileInfoMap}
            />
          )}
        </For>
      </div>
    </div>
  );
};
