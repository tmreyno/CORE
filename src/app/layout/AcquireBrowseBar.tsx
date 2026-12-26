// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Show } from "solid-js";
import { isAcquireEdition } from "@/utils/edition";
import type { AppShellState } from "../useAppShell";

export function AcquireBrowseBar(props: { shell: AppShellState }) {
  const { services, workspace, acquisition } = props.shell;
  const { acquireView, setAcquireView, setAcquireExportMode } = acquisition;
  const { fileManager } = services;
  const { collapsed: leftCollapsed, setCollapsed: setLeftCollapsed } = workspace.panels.left;
  const { collapsed: rightCollapsed, setCollapsed: setRightCollapsed } = workspace.panels.right;

  return (
    <>
      {/* Acquire browse mode: back to dashboard bar + panel toggles */}
      <Show when={isAcquireEdition() && acquireView() === "browse"}>
        <div class="flex items-center px-3 py-1 border-b border-border bg-bg-secondary">
          <button class="btn btn-ghost gap-1 text-xs py-1 px-2" onClick={() => setAcquireView("dashboard")}>
            ← Dashboard
          </button>
          <span class="text-xs text-txt-muted ml-2">Evidence Browser</span>

          {/* Selection summary + acquisition actions */}
          <div class="flex items-center gap-2 ml-4">
            <Show when={fileManager.selectedFiles().size > 0}>
              <span class="text-xs text-accent font-medium">
                {fileManager.selectedFiles().size} selected
              </span>
              <button
                class="btn-sm btn-primary gap-1 text-xs py-0.5 px-2"
                onClick={() => {
                  setAcquireExportMode("native");
                  setAcquireView("export");
                }}
              >
                Acquire Selected →
              </button>
              <button
                class="btn-sm btn-ghost text-xs py-0.5 px-1.5"
                onClick={() => {
                  // Deselect all
                  fileManager.discoveredFiles().forEach(f => {
                    if (fileManager.selectedFiles().has(f.path)) {
                      fileManager.toggleFileSelection(f.path);
                    }
                  });
                }}
              >
                Deselect All
              </button>
            </Show>
            <Show when={fileManager.selectedFiles().size === 0 && fileManager.discoveredFiles().length > 0}>
              <button
                class="btn-sm btn-ghost gap-1 text-xs py-0.5 px-2 text-txt-muted"
                onClick={() => fileManager.toggleSelectAll()}
              >
                Select All
              </button>
            </Show>
          </div>

          {/* Panel layout toggle — same 3-rect SVG as AppHeader */}
          <div class="ml-auto flex items-center gap-0.5">
            <div class="flex items-center justify-center p-1.5 rounded-md text-txt-muted">
              <svg class="w-7 h-4" viewBox="0 0 30 20" fill="none" xmlns="http://www.w3.org/2000/svg">
                <rect x="1" y="3" width="6" height="14" rx="1"
                  fill={leftCollapsed() ? "none" : "currentColor"}
                  stroke="currentColor" stroke-width="1.2"
                  opacity={leftCollapsed() ? "0.4" : "1"}
                  pointer-events="all"
                  class="cursor-pointer transition-all duration-150"
                  style={{ color: leftCollapsed() ? "var(--color-txt-muted)" : "var(--color-accent)" }}
                  onClick={() => setLeftCollapsed((prev) => !prev)}
                >
                  <title>{leftCollapsed() ? "Show Left Panel" : "Hide Left Panel"}</title>
                </rect>
                <rect x="9" y="3" width="12" height="14"
                  fill="currentColor"
                  stroke="currentColor" stroke-width="1.2" opacity="0.5"
                  pointer-events="all"
                  class="cursor-pointer transition-all duration-150"
                  onClick={() => {
                    const bothVisible = !leftCollapsed() && !rightCollapsed();
                    setLeftCollapsed(bothVisible);
                    setRightCollapsed(bothVisible);
                  }}
                >
                  <title>{!leftCollapsed() && !rightCollapsed() ? "Hide Both Panels" : "Show Both Panels"}</title>
                </rect>
                <rect x="23" y="3" width="6" height="14" rx="1"
                  fill={rightCollapsed() ? "none" : "currentColor"}
                  stroke="currentColor" stroke-width="1.2"
                  opacity={rightCollapsed() ? "0.4" : "1"}
                  pointer-events="all"
                  class="cursor-pointer transition-all duration-150"
                  style={{ color: rightCollapsed() ? "var(--color-txt-muted)" : "var(--color-accent)" }}
                  onClick={() => setRightCollapsed((prev) => !prev)}
                >
                  <title>{rightCollapsed() ? "Show Right Panel" : "Hide Right Panel"}</title>
                </rect>
              </svg>
            </div>
          </div>
        </div>
      </Show>
    </>
  );
}
