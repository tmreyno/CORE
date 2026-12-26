// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Show } from "solid-js";
import { isAcquireEdition } from "@/utils/edition";
import { useAppShell } from "@/app/useAppShell";
import { Dialogs } from "@/app/layout/Dialogs";
import { Header } from "@/app/layout/Header";
import { AcquireBrowseBar } from "@/app/layout/AcquireBrowseBar";
import { AcquisitionHome } from "@/app/layout/AcquisitionHome";
import { WorkspaceSidebar } from "@/app/layout/WorkspaceSidebar";
import { LeftPane } from "@/app/layout/LeftPane";
import { CenterPanel } from "@/app/layout/CenterPanel";
import { RightPane } from "@/app/layout/RightPane";
import { Status } from "@/app/layout/Status";

import { IntegrityContext } from "@/features/integrity/integrity";

import "../App.css";

if (import.meta.env.DEV) {
  import("@/utils/perfTestRunner");
}

export default function AppShell() {
  const shell = useAppShell();
  const { workspace, acquisition, viewer } = shell;
  const { setContainerRef, dragDrop } = viewer;
  const { panels } = workspace;
  const { collapsed: leftCollapsed, setCollapsed: setLeftCollapsed } = workspace.panels.left;
  const { collapsed: rightCollapsed, setCollapsed: setRightCollapsed } = workspace.panels.right;
  const { acquireView } = acquisition;

  return (
    <IntegrityContext.Provider value={workspace.integrity}>
      <div ref={setContainerRef} class="app-root" classList={{ 'is-resizing': panels.isDragging() }}>
        {/* Drag overlay */}
        <Show when={dragDrop.isDragging()}>
          <div class="fixed inset-0 z-[1000] bg-bg/90 flex items-center justify-center pointer-events-none">
            <div class={`p-12 rounded-2xl border-2 border-dashed transition-all ${dragDrop.isOver() ? "border-accent bg-accent/20 scale-105" : "border-border-subtle bg-bg-panel/50"}`}>
              <div class="text-6xl mb-4 text-center">📂</div>
              <div class="text-xl font-semibold text-txt text-center">
                {dragDrop.isOver() ? "Release to import" : "Drop evidence files here"}
              </div>
              <div class="text-sm text-txt-secondary text-center mt-2">
                E01, AD1, L01, Raw images, or archives
              </div>
            </div>
          </div>
        </Show>

        {/* Skip link for accessibility */}
        <a href="#main-content" class="skip-link">
          Skip to main content
        </a>

        <Dialogs shell={shell} />

        <Header shell={shell} />

        <AcquireBrowseBar shell={shell} />

        {/* Main Content Area — Acquire edition replaces three-panel layout */}
        <Show when={!isAcquireEdition() || acquireView() === "browse"} fallback={
          <AcquisitionHome shell={shell} />
        }>
          <main class="app-main">
            <WorkspaceSidebar shell={shell} />
            <LeftPane shell={shell} />

            {/* Left Resize Handle */}
            <div
              class="resize-handle"
              classList={{ collapsed: leftCollapsed() }}
              onMouseDown={panels.left.startDrag}
              onClick={() => leftCollapsed() && setLeftCollapsed(false)}
              onDblClick={panels.left.toggleCollapsed}
            >
              <Show when={leftCollapsed()}>
                <span class="expand-icon">›</span>
              </Show>
            </div>

            <CenterPanel shell={shell} />

            {/* Right Resize Handle */}
            <div
              class="resize-handle"
              classList={{ collapsed: rightCollapsed() }}
              onMouseDown={panels.right.startDrag}
              onClick={() => rightCollapsed() && setRightCollapsed(false)}
              onDblClick={panels.right.toggleCollapsed}
            >
              <Show when={rightCollapsed()}>
                <span class="expand-icon">‹</span>
              </Show>
            </div>

            <RightPane shell={shell} />
          </main>
        </Show>

        <Status shell={shell} />
      </div>
    </IntegrityContext.Provider>
  );
}
