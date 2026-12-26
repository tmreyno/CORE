// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * ViewerHeader — Header bar for ContainerEntryViewer.
 * Shows file name, size, source badges, detected format, and view mode toggle.
 */

import { Show, type Accessor } from "solid-js";
import { HiOutlineBookmark, HiOutlineDocument, HiOutlineArrowLeft, HiOutlineEye } from "@/shared/components/icons";
import { getBasename, getDirname } from "@/utils/pathUtils";
import { formatBytes } from "@/utils";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree";
import type { ContentDetectResult, EntryViewMode } from "./types";

export interface ViewerHeaderProps {
  entry: SelectedEntry;
  effectiveMode: Accessor<"hex" | "text" | "preview">;
  effectiveCanPreview: Accessor<boolean>;
  previewLoading: Accessor<boolean>;
  detectedFormat: Accessor<ContentDetectResult | null>;
  onBack?: () => void;
  onBookmarkEntry?: (entry: SelectedEntry) => void;
  onViewModeChange?: (mode: EntryViewMode) => void;
  onPreview: () => void;
  onClosePreview: () => void;
}

export function ViewerHeader(props: ViewerHeaderProps) {
  return (
    <div class="panel-header gap-2 flex-wrap">
      <Show when={props.onBack}>
        <button class="btn-text" onClick={props.onBack} title="Back to file list">
          <HiOutlineArrowLeft class="w-3 h-3" /> Back
        </button>
      </Show>
      <div class="row flex-1 min-w-24 overflow-hidden">
        <span
          class="text-sm text-txt truncate flex items-center gap-1.5"
          title={props.entry.entryPath}
        >
          <HiOutlineDocument class="w-3.5 h-3.5 shrink-0" /> {props.entry.name}
        </span>
        <span class="text-xs text-txt-muted">{formatBytes(props.entry.size)}</span>
        <Show when={props.entry.isDiskFile}>
          <span class="badge bg-bg-hover text-txt-secondary">
            Disk File
          </span>
        </Show>
        <Show when={props.entry.isVfsEntry}>
          <span class="badge bg-blue-700/50 text-blue-300">
            VFS
          </span>
        </Show>
        <Show when={props.entry.isArchiveEntry}>
          <span class="badge bg-purple-700/50 text-purple-300">
            Archive
          </span>
        </Show>
        <Show when={props.detectedFormat()}>
          <span
            class="badge bg-cyan-700/50 text-cyan-300"
            title={`Detected: ${props.detectedFormat()!.description} (${props.detectedFormat()!.mimeType})`}
          >
            {props.detectedFormat()!.description}
          </span>
        </Show>
      </div>

      <Show when={props.onBookmarkEntry && !props.entry.isDir}>
        <button class="btn-text shrink-0" title="Bookmark this file" onClick={() => props.onBookmarkEntry?.(props.entry)}>
          <HiOutlineBookmark class="w-4 h-4" /> Bookmark
        </button>
      </Show>

      {/* View mode toggle */}
      <Show when={props.onViewModeChange}>
        <div class="flex items-center gap-1">
          {/* Preview button */}
          <Show when={props.effectiveCanPreview() && !props.entry.isDir}>
            <button
              class={`px-2 py-1 text-xs rounded flex items-center gap-1 border ${
                props.effectiveMode() === "preview"
                  ? "bg-accent text-white border-accent"
                  : "bg-bg-panel border-border text-txt-secondary hover:text-txt hover:border-accent"
              }`}
              onClick={
                props.effectiveMode() === "preview" ? props.onClosePreview : props.onPreview
              }
              disabled={props.previewLoading()}
              title={
                props.effectiveMode() === "preview"
                  ? "Close preview"
                  : "Preview as document"
              }
            >
              <HiOutlineEye class="w-3 h-3" />
              {props.previewLoading()
                ? "Loading..."
                : props.effectiveMode() === "preview"
                  ? "Close"
                  : "Preview"}
            </button>
          </Show>

          {/* Hex/Text toggle */}
          <div class="flex items-center gap-0.5 bg-bg-panel rounded border border-border">
            <button
              class={`px-2 py-1 text-xs rounded ${
                props.effectiveMode() === "hex"
                  ? "bg-accent text-white"
                  : "text-txt-secondary hover:text-txt"
              }`}
              onClick={() => {
                props.onClosePreview();
                props.onViewModeChange?.("hex");
              }}
              title="View as hex"
            >
              Hex
            </button>
            <button
              class={`px-2 py-1 text-xs rounded ${
                props.effectiveMode() === "text"
                  ? "bg-accent text-white"
                  : "text-txt-secondary hover:text-txt"
              }`}
              onClick={() => {
                props.onClosePreview();
                props.onViewModeChange?.("text");
              }}
              title="View as text"
            >
              Text
            </button>
          </div>
        </div>
      </Show>
      <Show when={props.entry.containerPath && props.entry.containerPath !== props.entry.entryPath}>
        <div class="basis-full min-w-0 flex gap-2 items-center text-xs text-txt-muted select-text"
          title={`${props.entry.containerPath}::${props.entry.entryPath}`}>
          <span class="truncate max-w-[45%] text-txt-secondary font-medium">{getBasename(props.entry.containerPath)}</span>
          <Show when={getDirname(props.entry.entryPath)}>
            <span aria-hidden="true">›</span>
            <span class="truncate" dir="rtl"><bdi dir="ltr">{getDirname(props.entry.entryPath)}</bdi></span>
          </Show>
        </div>
      </Show>
    </div>
  );
}
