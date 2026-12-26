// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Component, Show, For, lazy, Suspense, type Accessor } from "solid-js";
import { CoreProgressBar } from "@core-suite/icons";
import {
  HiOutlineCircleStack,
  HiOutlineFolder,
  HiOutlineCpuChip,
  HiOutlineShieldExclamation,
  HiOutlineXCircle,
  HiOutlineArchiveBox,
  ChevronDownIcon,
  ChevronRightIcon,
} from "@/shared/components/icons";
import type { DiscoveredFile, ContainerInfo } from "@/types";
import type { AcquisitionTask, AcquisitionTaskType } from "../hooks/types";
import { formatDuration, formatBytes } from "./dashboardModel";

// Lazy-load the evidence collection form for inline review
const EvidenceCollectionPanel = lazy(() =>
  import("@/features/collections/components/EvidenceCollectionPanel").then((m) => ({
    default: m.EvidenceCollectionPanel,
  })),
);

// =============================================================================
// Task Card
// =============================================================================

interface TaskCardProps {
  task: AcquisitionTask;
  isCurrent: boolean;
  onToggleCollection: () => void;
  caseNumber?: Accessor<string | undefined>;
  projectName?: Accessor<string | undefined>;
  examinerName?: Accessor<string | undefined>;
  discoveredFiles?: Accessor<DiscoveredFile[]>;
  fileInfoMap?: Accessor<Map<string, ContainerInfo>>;
}

const TASK_TYPE_ICONS: Record<AcquisitionTaskType, Component<{ class?: string }>> = {
  memory: HiOutlineCpuChip,
  triage: HiOutlineShieldExclamation,
  physical: HiOutlineCircleStack,
  aff4: HiOutlineCircleStack,
  logical: HiOutlineFolder,
  export: HiOutlineArchiveBox,
};

const TASK_TYPE_COLORS: Record<AcquisitionTaskType, string> = {
  memory: "text-orange-400",
  triage: "text-red-400",
  physical: "text-blue-400",
  aff4: "text-violet-400",
  logical: "text-emerald-400",
  export: "text-amber-400",
};

export const TaskCard: Component<TaskCardProps> = (p) => {
  const Icon = TASK_TYPE_ICONS[p.task.type];
  const color = TASK_TYPE_COLORS[p.task.type];
  const isRunning = () => p.task.status === "running";
  const isCompleted = () => p.task.status === "completed";
  const isFailed = () => p.task.status === "failed";
  const isCancelled = () => p.task.status === "cancelled";
  const isPending = () => p.task.status === "pending";

  return (
    <div
      class="flex flex-col border border-border rounded-lg overflow-hidden"
      classList={{
        "border-accent/30 bg-accent/5": isRunning(),
        "border-success/30 bg-success/5": isCompleted(),
        "border-error/30 bg-error/5": isFailed(),
        "border-warning/30 bg-warning/5": isCancelled(),
      }}
    >
      {/* Task header */}
      <div class="flex items-center gap-2 px-2 py-1.5">
        <Icon class={`w-4 h-4 ${color} shrink-0`} />
        <span class="text-xs font-medium text-txt flex-1 truncate">{p.task.label}</span>
        <span class="text-2xs text-txt-muted truncate max-w-[160px]" title={p.task.source}>
          {p.task.sourceLabel}
        </span>
        {/* Status badge */}
        <Show when={isPending()}>
          <span class="badge bg-bg-secondary text-txt-muted">Pending</span>
        </Show>
        <Show when={isRunning()}>
          <span class="badge bg-accent/10 text-accent">Running</span>
        </Show>
        <Show when={isCompleted()}>
          <span class="badge bg-success/10 text-success">
            {p.task.result?.verified === true ? "Verified" : "Done (unverified)"}
          </span>
        </Show>
        <Show when={isFailed()}>
          <span class="badge bg-error/10 text-error">Failed</span>
        </Show>
        <Show when={isCancelled()}>
          <span class="badge bg-warning/10 text-warning">Cancelled</span>
        </Show>
      </div>

      {/* Progress bar for running tasks */}
      <Show when={isRunning() && p.task.progress}>
        <div class="flex flex-col gap-0.5 px-2 pb-1.5">
          <CoreProgressBar progress={p.task.progress!.percent} height={4} showSpinner={false} />
          <div class="flex items-center gap-2">
            <span class="text-2xs text-txt-muted">{p.task.progress!.percent.toFixed(1)}%</span>
            <Show when={p.task.progress!.phase}>
              <span class="text-2xs text-txt-muted">{p.task.progress!.phase}</span>
            </Show>
            <Show when={p.task.progress!.bytesProcessed > 0}>
              <span class="text-2xs text-txt-muted">{formatBytes(p.task.progress!.bytesProcessed)}</span>
            </Show>
          </div>
          <Show when={p.task.progress!.currentFile}>
            <span class="text-2xs text-txt-muted truncate">{p.task.progress!.currentFile}</span>
          </Show>
        </div>
      </Show>

      {/* Result summary for completed tasks */}
      <Show when={isCompleted() && p.task.result}>
        <div class="flex flex-col gap-0.5 px-2 pb-1.5 border-t border-border pt-1.5">
          <div class="flex items-center justify-between gap-2">
            <span class="text-2xs text-txt-muted">Output</span>
            <span
              class="text-2xs font-mono text-txt break-all select-text"
              title={p.task.result!.outputPath}
            >
              {p.task.result!.outputPath}
            </span>
          </div>
          <div class="flex items-center justify-between gap-2">
            <span class="text-2xs text-txt-muted">Size</span>
            <span class="text-2xs text-txt">{formatBytes(p.task.result!.outputSize)}</span>
          </div>
          <div class="flex items-center justify-between gap-2">
            <span class="text-2xs text-txt-muted">Duration</span>
            <span class="text-2xs text-txt">{formatDuration(p.task.result!.durationMs)}</span>
          </div>
          <p class="text-xs text-txt-secondary">
            {p.task.result!.verified === true
              ? "Verified. "
              : "Check the acquisition log and verify the output before review. "}
            In CORE, open the examination project and choose Evidence → Add evidence for the first
            segment.
          </p>
          <Show when={Object.keys(p.task.result!.hashes).length > 0}>
            <For each={Object.entries(p.task.result!.hashes)}>
              {([algo, hash]) => (
                <div class="flex items-center justify-between gap-2">
                  <span class="text-2xs text-txt-muted uppercase">{algo}</span>
                  <span class="text-compact font-mono text-txt truncate">{hash}</span>
                </div>
              )}
            </For>
          </Show>
        </div>

        {/* Collapsible evidence collection form */}
        <Show when={p.task.collectionId}>
          <button
            class="flex items-center gap-1.5 px-2 py-1 text-2xs text-accent cursor-pointer hover:bg-bg-hover"
            onClick={p.onToggleCollection}
          >
            <Show when={p.task.collectionExpanded} fallback={<ChevronRightIcon class="w-3 h-3" />}>
              <ChevronDownIcon class="w-3 h-3" />
            </Show>
            <span>Evidence Collection Form</span>
          </button>
          <Show when={p.task.collectionExpanded}>
            <div class="border-t border-border">
              <Suspense fallback={<div class="p-3 text-xs text-txt-muted">Loading form...</div>}>
                <EvidenceCollectionPanel
                  collectionId={p.task.collectionId}
                  caseNumber={p.caseNumber?.()}
                  projectName={p.projectName?.()}
                  examinerName={p.examinerName?.()}
                  discoveredFiles={p.discoveredFiles?.() ?? []}
                  fileInfoMap={p.fileInfoMap?.() ?? new Map()}
                />
              </Suspense>
            </div>
          </Show>
        </Show>
      </Show>

      {/* Error message */}
      <Show when={isFailed() && p.task.error}>
        <div class="flex items-center gap-1.5 px-2 py-1 bg-error/5">
          <HiOutlineXCircle class="w-3.5 h-3.5 text-error shrink-0" />
          <span class="text-2xs text-error truncate">{p.task.error}</span>
        </div>
      </Show>
    </div>
  );
};
