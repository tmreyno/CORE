// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Component, Show, For, createSignal, createMemo, type Accessor } from "solid-js";
import {
  HiOutlineCircleStack,
  HiOutlineFolderOpen,
  HiOutlineCpuChip,
  HiOutlineShieldExclamation,
  HiOutlinePlayCircle,
  HiOutlineTrash,
  ChevronDownIcon,
  ChevronRightIcon,
} from "@/shared/components/icons";
import type { DriveInfo } from "../api/drives";
import {
  PhysicalDevicePicker,
  SectorRecovery,
  isPhysicalDevice,
} from "@/features/export/components/export/PhysicalDevicePicker";
import { DriveTreeBrowser } from "@/features/export/components/export-panel/DriveTreeBrowser";
import type { AcquisitionTaskType, AcquisitionTaskConfig } from "../hooks/types";
import type { SelectedSource } from "./dashboardModel";
import { basename } from "./dashboardModel";

// =============================================================================
// Selection Phase
// =============================================================================

interface SelectionPhaseProps {
  selectedSources: Accessor<SelectedSource[]>;
  includeMemory: Accessor<boolean>;
  setIncludeMemory: (v: boolean) => void;
  includeTriage: Accessor<boolean>;
  setIncludeTriage: (v: boolean) => void;
  triageSecrets: Accessor<boolean>;
  setTriageSecrets: (v: boolean) => void;
  onRemoveSource: (path: string) => void;
  onUpdateType: (path: string, type: AcquisitionTaskType) => void;
  onUpdateConfig: (path: string, updates: Partial<AcquisitionTaskConfig>) => void;
  canStart: Accessor<boolean>;
  onStart: () => void;
  onBrowse: () => void;
  onIdentify: () => void;
  onQuickVerify?: () => void;
  destination: Accessor<string>;
  destinationMessage: Accessor<string>;
  onBrowseDestination: () => void;
  onSelectSource: (path: string) => void;
  selectedPaths: Accessor<Set<string>>;
  initialDrives?: DriveInfo[];
}

export const SelectionPhase: Component<SelectionPhaseProps> = (p) => {
  const [showDriveBrowser, setShowDriveBrowser] = createSignal(true);
  const [expandedConfig, setExpandedConfig] = createSignal<string | null>(null);
  const itemCount = createMemo(() => {
    let count = p.selectedSources().length;
    if (p.includeMemory()) count++;
    if (p.includeTriage()) count++;
    return count;
  });

  return (
    <div class="flex flex-col gap-2 p-2.5">
      <div class="flex items-center justify-between gap-2 pb-1">
        <h2 class="text-xs font-semibold text-txt uppercase tracking-wider">
          Select Evidence to Capture
        </h2>
        <div class="flex items-center gap-1.5">
          <Show
            when={p.destination()}
            fallback={<span class="text-2xs text-warning">No output folder set</span>}
          >
            <span
              class="text-2xs text-txt-muted font-mono truncate max-w-[200px]"
              title={p.destination()}
            >
              {basename(p.destination())}
            </span>
          </Show>
          <button class="icon-btn-sm" onClick={p.onBrowseDestination} title="Choose output folder">
            <HiOutlineFolderOpen class="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
      <Show when={p.destinationMessage()}>
        <div class="rounded border border-warning/30 bg-warning/10 px-2 py-1 text-2xs text-warning">
          {p.destinationMessage()}
        </div>
      </Show>

      {/* Volatile data toggles */}
      <div class="flex flex-col gap-1.5">
        <span class="text-2xs uppercase tracking-wider font-medium text-txt-muted">Volatile Data</span>
        <div class="flex flex-col gap-1">
          <label class="flex items-center gap-2 px-2 py-1.5 rounded hover:bg-bg-hover cursor-pointer">
            <input
              type="checkbox"
              checked={p.includeMemory()}
              onChange={(e) => p.setIncludeMemory(e.currentTarget.checked)}
              class="w-3.5 h-3.5 rounded border border-border accent-accent shrink-0"
            />
            <HiOutlineCpuChip class="w-4 h-4 text-orange-400" />
            <div class="flex flex-col">
              <span class="text-xs font-medium text-txt">Memory Capture</span>
              <span class="text-2xs text-txt-muted">Capture live RAM — highest priority</span>
            </div>
          </label>
        </div>
        <div class="flex flex-col gap-1">
          <label class="flex items-center gap-2 px-2 py-1.5 rounded hover:bg-bg-hover cursor-pointer">
            <input
              type="checkbox"
              checked={p.includeTriage()}
              onChange={(e) => p.setIncludeTriage(e.currentTarget.checked)}
              class="w-3.5 h-3.5 rounded border border-border accent-accent shrink-0"
            />
            <HiOutlineShieldExclamation class="w-4 h-4 text-red-400" />
            <div class="flex flex-col flex-1">
              <span class="text-xs font-medium text-txt">Quick Triage</span>
              <span class="text-2xs text-txt-muted">Scan key artifacts, browser data, credentials</span>
            </div>
          </label>
          <Show when={p.includeTriage()}>
            <label class="flex items-center gap-2 pl-8 py-0.5 cursor-pointer">
              <input
                type="checkbox"
                checked={p.triageSecrets()}
                onChange={(e) => p.setTriageSecrets(e.currentTarget.checked)}
                class="w-3.5 h-3.5 rounded border border-border accent-accent shrink-0"
              />
              <span class="text-2xs text-txt-muted">Scan for secrets</span>
            </label>
          </Show>
        </div>
      </div>

      {/* Inline Drive Browser */}
      <div class="flex flex-col border border-border rounded-lg overflow-hidden">
        <button
          class="flex items-center gap-2 px-2.5 py-1.5 bg-bg-secondary cursor-pointer hover:bg-bg-hover"
          onClick={() => setShowDriveBrowser((v) => !v)}
        >
          <HiOutlineCircleStack class="w-3.5 h-3.5 text-accent shrink-0" />
          <span class="text-xs font-medium text-txt">Select Sources</span>
          <Show when={p.selectedSources().length > 0}>
            <span class="text-2xs text-accent">({p.selectedSources().length})</span>
          </Show>
          <div class="flex-1" />
          <Show when={showDriveBrowser()} fallback={<ChevronRightIcon class="w-3 h-3 text-txt-muted" />}>
            <ChevronDownIcon class="w-3 h-3 text-txt-muted" />
          </Show>
        </button>
        <Show when={showDriveBrowser()}>
          <div class="max-h-[280px] overflow-y-auto">
            <PhysicalDevicePicker onSelect={p.onSelectSource} />
            <DriveTreeBrowser
              onSelectSource={p.onSelectSource}
              selectedPaths={() => p.selectedPaths()}
              fillHeight={false}
              initialDrives={p.initialDrives}
            />
          </div>
        </Show>
      </div>

      {/* Selected sources */}
      <div class="flex flex-col gap-1.5">
        <Show when={p.selectedSources().length > 0}>
          <span class="text-2xs uppercase tracking-wider font-medium text-txt-muted">
            Queued Sources
            <span class="text-accent ml-1">({p.selectedSources().length})</span>
          </span>
        </Show>
        <Show when={p.selectedSources().length > 0} fallback={null}>
          <div class="flex flex-col gap-1">
            <For each={p.selectedSources()}>
              {(src) => {
                const isExpanded = () => expandedConfig() === src.path;
                const fmt = () =>
                  src.type === "physical"
                    ? src.config.format || "e01"
                    : src.type === "logical"
                      ? "l01"
                      : src.type === "aff4"
                        ? "aff4"
                        : "7z";
                const showCompression = () => fmt() === "e01" || fmt() === "l01" || fmt() === "aff4";
                const showSegment = () =>
                  fmt() === "e01" || fmt() === "raw" || fmt() === "l01" || fmt() === "7z";
                const showHashToggles = () => true;
                return (
                  <div class="flex flex-col border border-border rounded-lg overflow-hidden">
                    <div class="flex items-center gap-2 px-2 py-1.5 bg-bg-secondary">
                      <button
                        class="shrink-0 p-0"
                        onClick={() => setExpandedConfig(isExpanded() ? null : src.path)}
                        title="Configure options"
                      >
                        <Show
                          when={isExpanded()}
                          fallback={<ChevronRightIcon class="w-3 h-3 text-txt-muted" />}
                        >
                          <ChevronDownIcon class="w-3 h-3 text-txt-muted" />
                        </Show>
                      </button>
                      <HiOutlineCircleStack class="w-3.5 h-3.5 text-accent shrink-0" />
                      <span class="text-xs font-medium text-txt truncate flex-1" title={src.path}>
                        {src.label}
                      </span>
                      <select
                        class="text-2xs px-1.5 py-0.5 bg-bg border border-border rounded cursor-pointer"
                        value={
                          src.type === "physical"
                            ? src.config.format || "e01"
                            : src.type === "logical"
                              ? "l01"
                              : src.type === "aff4"
                                ? "aff4"
                                : "7z"
                        }
                        onChange={(e) => {
                          const val = e.currentTarget.value;
                          if (val === "e01" || val === "raw") {
                            p.onUpdateType(src.path, "physical");
                            p.onUpdateConfig(src.path, { format: val });
                          } else if (val === "l01") {
                            p.onUpdateType(src.path, "logical");
                            p.onUpdateConfig(src.path, { format: "l01" });
                          } else if (val === "aff4") {
                            p.onUpdateType(src.path, "aff4");
                            p.onUpdateConfig(src.path, { format: "aff4" });
                          } else if (val === "7z") {
                            p.onUpdateType(src.path, "export");
                            p.onUpdateConfig(src.path, { format: "7z" });
                          }
                        }}
                      >
                        <option value="e01">E01</option>
                        <option value="raw">Raw (.dd)</option>
                        <option value="l01">L01</option>
                        <option value="aff4">AFF4</option>
                        <option value="7z">7z</option>
                      </select>
                      <button
                        class="icon-btn-sm text-txt-muted hover:text-error"
                        onClick={() => p.onRemoveSource(src.path)}
                        title="Remove"
                      >
                        <HiOutlineTrash class="w-3.5 h-3.5" />
                      </button>
                    </div>
                    <div class="px-2 py-1 border-t border-border bg-bg">
                      <span class="font-mono text-compact text-txt-muted truncate">{src.path}</span>
                    </div>
                    {/* Per-source config panel */}
                    <Show when={isExpanded()}>
                      <div class="px-3 py-2 border-t border-border bg-bg space-y-2">
                        {/* Compression */}
                        <Show when={showCompression()}>
                          <div class="flex items-center gap-2">
                            <span class="text-2xs text-txt-muted w-20 shrink-0">Compression</span>
                            <select
                              class="text-2xs px-1.5 py-0.5 bg-bg-secondary border border-border rounded flex-1"
                              value={src.config.compression || "none"}
                              onChange={(e) =>
                                p.onUpdateConfig(src.path, {
                                  compression: e.currentTarget.value as "none" | "fast" | "best",
                                })
                              }
                            >
                              <option value="none">None</option>
                              <option value="fast">Fast</option>
                              <option value="best">Best</option>
                            </select>
                          </div>
                        </Show>
                        {/* Segment size */}
                        <Show when={showSegment()}>
                          <div class="flex items-center gap-2">
                            <span class="text-2xs text-txt-muted w-20 shrink-0">Split Size</span>
                            <select
                              class="text-2xs px-1.5 py-0.5 bg-bg-secondary border border-border rounded flex-1"
                              value={String((src.config.segmentSize || 0) / (1024 * 1024))}
                              onChange={(e) =>
                                p.onUpdateConfig(src.path, {
                                  segmentSize: Number(e.currentTarget.value) * 1024 * 1024,
                                })
                              }
                            >
                              <option value="0">No splitting</option>
                              <option value="650">650 MB (CD)</option>
                              <option value="2048">2 GB (default)</option>
                              <option value="4096">4 GB (FAT32)</option>
                              <option value="4700">4.7 GB (DVD)</option>
                            </select>
                          </div>
                        </Show>
                        <Show when={src.type === "physical" && isPhysicalDevice(src.path)}>
                          <SectorRecovery
                            checked={src.config.zeroFillUnreadable === true}
                            onChange={(zeroFillUnreadable) =>
                              p.onUpdateConfig(src.path, { zeroFillUnreadable })
                            }
                          />
                        </Show>
                        {/* Hash algorithms */}
                        <Show when={showHashToggles()}>
                          <div class="flex items-center gap-2">
                            <span class="text-2xs text-txt-muted w-20 shrink-0">Hash</span>
                            <div class="flex items-center gap-3">
                              <label class="flex items-center gap-1 cursor-pointer">
                                <input
                                  type="checkbox"
                                  checked={src.config.hashMd5 ?? false}
                                  onChange={(e) =>
                                    p.onUpdateConfig(src.path, { hashMd5: e.currentTarget.checked })
                                  }
                                  class="w-3 h-3 rounded border border-border accent-accent"
                                />
                                <span class="text-2xs text-txt">MD5</span>
                              </label>
                              <label class="flex items-center gap-1 cursor-pointer">
                                <input
                                  type="checkbox"
                                  checked={src.config.hashSha1 ?? false}
                                  onChange={(e) =>
                                    p.onUpdateConfig(src.path, { hashSha1: e.currentTarget.checked })
                                  }
                                  class="w-3 h-3 rounded border border-border accent-accent"
                                />
                                <span class="text-2xs text-txt">SHA-1</span>
                              </label>
                              <label class="flex items-center gap-1 cursor-pointer">
                                <input
                                  type="checkbox"
                                  checked={src.config.hashSha256 ?? false}
                                  onChange={(e) =>
                                    p.onUpdateConfig(src.path, { hashSha256: e.currentTarget.checked })
                                  }
                                  class="w-3 h-3 rounded border border-border accent-accent"
                                />
                                <span class="text-2xs text-txt">SHA-256</span>
                              </label>
                            </div>
                          </div>
                        </Show>
                      </div>
                    </Show>
                  </div>
                );
              }}
            </For>
          </div>
        </Show>
      </div>

      {/* Start button */}
      <div class="flex items-center justify-between gap-2 px-3 py-1.5 border-t border-border bg-bg-secondary shrink-0 mt-auto">
        <div class="flex items-center gap-2 text-xs text-txt-muted">
          <Show when={itemCount() > 0}>
            <span>
              {itemCount()} task{itemCount() !== 1 ? "s" : ""} queued
            </span>
          </Show>
        </div>
        <button class="btn btn-primary gap-1.5" disabled={!p.canStart()} onClick={p.onStart}>
          <HiOutlinePlayCircle class="w-4 h-4" />
          Start Acquisition
        </button>
      </div>
    </div>
  );
};
