// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { For, Show, createMemo, createSignal, type Accessor } from "solid-js";
import { HiOutlineArchiveBox, HiOutlineBookmark, HiOutlineClock, HiOutlineFolderOpen } from "@/shared/components/icons";
import { formatBytes } from "@/utils";
import type { ProjectActions } from "./types";

interface EmptyStateProjectActiveProps {
  projectName?: Accessor<string | null>;
  projectRoot?: Accessor<string | null>;
  evidenceCount?: Accessor<number>;
  actions?: ProjectActions;
}

/** Shown when a project is loaded but no file is selected. */
export function EmptyStateProjectActive(props: EmptyStateProjectActiveProps) {
  const [query, setQuery] = createSignal("");
  const matches = createMemo(() => {
    const term = query().trim().toLowerCase();
    const files = props.actions?.files() ?? [];
    return term ? files.filter(file => file.path.toLowerCase().includes(term)) : files;
  });

  return (
    <div class="w-full min-w-0 max-w-3xl m-auto p-5 space-y-5">
      <header>
        <p class="text-xs text-accent font-semibold">Current project</p>
        <h2 class="text-txt font-semibold text-xl break-words">{props.projectName?.() || "Project ready"}</h2>
        <p class="font-mono text-xs break-all">{props.projectRoot?.()}</p>
      </header>
      <Show when={props.actions?.onBrowse}>
        <section class="space-y-2">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <h3 class="font-semibold text-txt">Evidence ({props.evidenceCount?.() ?? 0})</h3>
            <button class="btn btn-secondary btn-sm" onClick={() => props.actions?.onBrowse?.()}>
              <HiOutlineFolderOpen class="w-4 h-4" /> Browse evidence
            </button>
          </div>
          <Show when={props.evidenceCount?.()} fallback={
            <div class="p-4 rounded-lg bg-bg-secondary space-y-2">
              <p class="text-txt">No evidence discovered yet.</p>
              <Show when={props.actions?.onScan} fallback={<p>Open the desktop app to scan for evidence.</p>}>
                <Show when={props.actions?.scanDir().trim()} fallback={<p>Choose an evidence folder in the toolbar to scan it.</p>}>
                  <p class="font-mono text-xs break-all">{props.actions?.scanDir()}</p>
                  <button class="btn btn-primary" disabled={props.actions?.busy()} onClick={() => props.actions?.onScan?.()}>
                    Scan for evidence
                  </button>
                </Show>
              </Show>
            </div>
          }>
            <Show when={!props.actions?.coverage} fallback={props.actions?.coverage?.()}>
            <input type="search" class="w-full bg-bg-secondary text-txt border border-border rounded-md px-3 py-2"
              aria-label="Find evidence by name or path" placeholder="Filter container names and paths"
              value={query()} onInput={event => setQuery(event.currentTarget.value)} />
            <div class="border border-border rounded-lg overflow-hidden divide-y divide-border">
              <For each={matches().slice(0, 5)} fallback={<p class="p-3">No matching files. Try another name or path.</p>}>
                {file => (
                  <button class="flex w-full items-center text-left gap-3 p-3 hover:bg-bg-hover focus-visible:bg-bg-hover"
                    title={file.path} disabled={props.actions?.busy()} onClick={() => props.actions?.onSelect(file)}>
                    <HiOutlineArchiveBox class="w-4 h-4 shrink-0 text-accent" />
                    <span class="min-w-0 flex-1">
                      <span class="block truncate text-txt font-medium">{file.filename}</span>
                      <span class="block truncate text-xs">{file.path}</span>
                    </span>
                    <span class="text-xs">{formatBytes(file.size)}</span>
                  </button>
                )}
              </For>
            </div>
            <Show when={matches().length > 5}>
              <p class="text-xs">Showing 5 of {matches().length}. Refine your search or browse all evidence.</p>
            </Show>
            </Show>
          </Show>
        </section>
      </Show>
      <div class="flex flex-wrap gap-2">
        <Show when={props.actions?.onSearch && props.evidenceCount?.()}>
          <button class="btn btn-primary btn-sm" onClick={() => props.actions?.onSearch?.()}>Search evidence</button>
        </Show>
        <Show when={props.actions?.onReport}>
          <button class="btn btn-secondary btn-sm" onClick={() => props.actions?.onReport?.()}>New report</button>
        </Show>
        <Show when={props.actions?.onSaved}>
          <button class="btn btn-secondary btn-sm" onClick={() => props.actions?.onSaved?.()}>
            <HiOutlineBookmark class="w-4 h-4" /> Bookmarks &amp; notes
          </button>
        </Show>
        <Show when={props.actions?.onActivity}>
          <button class="btn btn-secondary btn-sm" onClick={() => props.actions?.onActivity?.()}>
            <HiOutlineClock class="w-4 h-4" /> Activity timeline
          </button>
        </Show>
      </div>
    </div>
  );
}
