// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * ProjectDashboard - Overview panel showing project statistics,
 * recent activity, evidence summary, and quick actions.
 */

import { Component, Show, For, createSignal, createMemo, onMount } from "solid-js";
import * as native from "@/features/projects/api/native";
import {
  HiOutlineBookmark,
  HiOutlineDocumentText,
  HiOutlineClock,
  HiOutlineTag,
  HiOutlineUser,
  HiOutlineArrowUpTray,
  HiOutlineClipboardDocumentList,
  HiOutlineFolderOpen,
  HiOutlinePlusCircle,
} from "@/shared/components/icons";
import type { ProjectDbStats } from "@/types/projectDb";
import { formatBytes } from "@/utils";
import { logger } from "@/utils/logger";
import { isTauri } from "@/utils/platform";
import type { ProjectDashboardProps } from "./types";
import { formatTimeAgo } from "./helpers";
import { StatCard } from "./StatCard";

const log = logger.scope("ProjectDashboard");

export const ProjectDashboard: Component<ProjectDashboardProps> = (props) => {
  const [dbStats, setDbStats] = createSignal<ProjectDbStats | null>(null);

  const walHealthLabel = createMemo(() => {
    const stats = dbStats();
    if (!stats) return "—";
    const checkpoint = stats.lastWalCheckpoint;
    if (!checkpoint) return stats.walExists ? "pending" : "clear";
    if (checkpoint.blocked) {
      return checkpoint.busyReaders > 0 ? `blocked (${checkpoint.busyReaders} busy)` : "blocked";
    }
    return checkpoint.mode;
  });

  // Try to load db stats (non-blocking)
  onMount(async () => {
    if (!isTauri) {
      return;
    }

    try {
      const stats = await native.projectDbGetStats<ProjectDbStats>();
      setDbStats(stats);
    } catch {
      log.debug("Could not load DB stats (db may not be open)");
    }
  });

  // ---------- Derived project data ----------

  const projectName = createMemo(() => props.project()?.name ?? "No Project");
  const projectDesc = createMemo(() => props.project()?.description ?? "");
  const createdAt = createMemo(() => {
    const d = props.project()?.created_at;
    return d ? new Date(d).toLocaleDateString() : "—";
  });
  const savedAt = createMemo(() => {
    const d = props.project()?.saved_at;
    return d ? new Date(d).toLocaleString() : "—";
  });

  const evidenceCount = createMemo(() => props.discoveredFiles().length);
  const totalEvidenceSize = createMemo(() =>
    props.discoveredFiles().reduce((sum, f) => sum + (f.total_segment_size ?? f.size ?? 0), 0),
  );
  // Hash history also includes nested entries and files outside the current scan.
  const progress = createMemo(() => {
    const hashes = props.fileHashMap();
    let hashed = 0;
    let verified = 0;
    let saved = 0;
    const issues = [];
    const metadata = props.fileInfoMap?.();
    const rows = props.fileStatusMap?.();
    const failures = props.verificationErrors?.();
    for (const file of props.discoveredFiles()) {
      const info = hashes.get(file.path);
      const row = rows?.get(file.path);
      const missing = metadata?.get(file.path)?.ad1?.missing_segments;
      const warning = missing?.length ? `Missing ${missing.join(", ")}`
        : (row?.status === "error" && row.error) || failures?.get(file.path)?.error;
      if (warning) issues.push({ file, warning });
      else if (info?.fromProjectCache) saved++;
      else if (info?.hash) {
        hashed++;
        if (info.verified === true) verified++;
        if (info.verified === false) issues.push({ file, warning: "Hash mismatch" });
      }
    }
    return { hashed, verified, saved, issues };
  });

  const sessionCount = createMemo(() => props.project()?.sessions?.length ?? 0);
  const tagCount = createMemo(() => props.project()?.tags?.length ?? 0);
  const reportCount = createMemo(() => Math.max(dbStats()?.totalReports ?? 0, props.project()?.reports?.length ?? 0));
  const activityCount = createMemo(() => props.project()?.activity_log?.length ?? 0);

  const currentUser = createMemo(() => props.project()?.current_user ?? "—");
  const userCount = createMemo(() => props.project()?.users?.length ?? 0);

  // Recent activity (last 3 entries)
  const recentActivity = createMemo(() => {
    const activityLog = props.project()?.activity_log;
    if (!activityLog || activityLog.length === 0) return [];
    return activityLog.slice(0, 3);
  });

  // Evidence type breakdown
  const evidenceByType = createMemo(() => {
    const counts: Record<string, number> = {};
    for (const f of props.discoveredFiles()) {
      const dotIdx = f.filename.lastIndexOf(".");
      const ext = dotIdx >= 0 ? f.filename.substring(dotIdx + 1).toUpperCase() : "OTHER";
      counts[ext] = (counts[ext] || 0) + 1;
    }
    return Object.entries(counts).sort((a, b) => b[1] - a[1]);
  });

  return (
    <div class="flex-1 flex flex-col overflow-y-auto p-3 gap-4">
      {/* === Project Header === */}
      <Show
        when={props.project()}
        fallback={
          <div class="flex-1 flex items-center justify-center text-txt-muted text-sm">
            <div class="text-center space-y-2">
              <span class="text-3xl"><HiOutlineFolderOpen class="w-8 h-8 mx-auto text-accent" /></span>
              <p>No project loaded</p>
              <p class="text-xs">Open or create a project to see the dashboard</p>
              <Show when={props.onOpenProject || props.onNewProject}>
                <div class="flex flex-wrap items-center justify-center gap-2 pt-2">
                  <Show when={props.onNewProject}>
                    <button class="btn btn-primary btn-sm" onClick={() => props.onNewProject?.()}>
                      <HiOutlinePlusCircle class="w-4 h-4" />
                      New Project
                    </button>
                  </Show>
                  <Show when={props.onOpenProject}>
                    <button class="btn btn-secondary btn-sm" onClick={() => props.onOpenProject?.()}>
                      <HiOutlineFolderOpen class="w-4 h-4" />
                      Open Project
                    </button>
                  </Show>
                </div>
              </Show>
            </div>
          </div>
        }
      >
        <div class="space-y-1">
          <h2 class="text-base font-semibold text-txt truncate" title={projectName()}>
            {projectName()}
          </h2>
          <Show when={projectDesc()}>
            <p class="text-xs text-txt-muted line-clamp-2">{projectDesc()}</p>
          </Show>
          <div class="flex flex-wrap items-center gap-x-2 text-2xs text-txt-muted">
            <span>Created {createdAt()}</span>
            <span>{props.modified ? "Unsaved changes" : `Saved ${savedAt()}`}</span>
          </div>
        </div>

        {props.health}
        <section class="space-y-2 text-xs">
          <div class="flex items-center justify-between">
            <h3 class="font-semibold text-txt">Evidence progress</h3>
            <Show when={props.canBrowseEvidence !== false && props.onNavigateTab}>
              <button class="text-accent hover:underline" onClick={() => props.onNavigateTab?.("evidence")}>Browse</button>
            </Show>
          </div>
          <Show when={evidenceCount()} fallback={<p class="text-txt-muted">No evidence discovered yet.</p>}>
            <progress class="block w-full h-1.5 accent-accent" aria-label="Evidence hashed" max={evidenceCount()} value={progress().hashed} />
            <div class="flex flex-wrap justify-between gap-1 text-txt-secondary">
              <span>{progress().hashed} of {evidenceCount()} hashed</span>
              <span>{progress().verified} verified</span>
            </div>
          </Show>
        </section>

        <Show when={progress().saved}>
          <p class="text-xs text-txt-muted">{progress().saved} saved {progress().saved === 1 ? "hash needs" : "hashes need"} rechecking.</p>
        </Show>
        <Show when={progress().issues.length}>
          <section class="rounded-lg border border-warning/40 p-2 space-y-1 text-xs">
            <h3 class="font-semibold text-warning">Needs review ({progress().issues.length})</h3>
            <div class="max-h-32 overflow-auto">
              <For each={progress().issues}>{({file, warning}) => (
                <button class="w-full text-left rounded p-1 hover:bg-bg-hover" title={file.path}
                  disabled={!props.onReview || props.canBrowseEvidence === false}
                  onClick={() => props.onReview?.(file)}>
                  <span class="block truncate font-medium text-txt">{file.filename}</span>
                  <span class="block break-words text-txt-secondary">{warning}</span>
                </button>
              )}</For>
            </div>
          </section>
        </Show>
        <Show when={props.onSearch && evidenceCount()}>
          <button class="btn btn-secondary btn-sm w-full flex-wrap" onClick={() => props.onSearch?.()}>
            Search evidence
            <Show when={props.indexStatus?.()}><span class="text-xs text-txt-muted">{props.indexStatus?.()}</span></Show>
          </button>
        </Show>

        <div class="grid grid-cols-2 gap-2">
          <StatCard icon={HiOutlineBookmark} label="Bookmarks" value={props.bookmarkCount()} onClick={() => props.onNavigateTab?.("bookmarks")} />
          <StatCard icon={HiOutlineDocumentText} label="Notes" value={props.noteCount()} onClick={props.onOpenNotes} />
          <StatCard icon={HiOutlineTag} label="Tags" value={tagCount()} />
          <StatCard icon={HiOutlineUser} label="Sessions" value={sessionCount()} />
        </div>
        <div class="flex flex-wrap gap-2">
          <Show when={props.onReport}>
            <button class="btn btn-secondary btn-sm" onClick={props.onReport}>
              <HiOutlineClipboardDocumentList class="w-4 h-4" /> Reports {reportCount() ? "("+reportCount()+")" : ""}
            </button>
          </Show>
          <Show when={props.onExport}>
            <button class="btn btn-secondary btn-sm" onClick={props.onExport}>
              <HiOutlineArrowUpTray class="w-4 h-4" /> Export files
            </button>
          </Show>
        </div>

        {/* === Recent Activity === */}
        <Show when={recentActivity().length > 0}>
          <div class="space-y-2">
            <div class="flex items-center justify-between">
              <h3 class="text-xs font-semibold text-txt-secondary uppercase tracking-wider">Recent Activity</h3>
              <button class="text-2xs text-accent hover:underline" onClick={() => props.onNavigateTab?.("activity")}>
                View all ({activityCount()})
              </button>
            </div>
            <div class="space-y-0.5">
              <For each={recentActivity()}>
                {(entry) => {
                  const time = new Date(entry.timestamp);
                  const ago = formatTimeAgo(time);
                  return (
                    <div class="flex items-start gap-2 px-2 py-1.5 rounded hover:bg-bg-hover text-xs group">
                      <HiOutlineClock class="w-3 h-3 text-txt-muted mt-0.5 flex-shrink-0" />
                      <div class="flex-1 min-w-0">
                        <p class="text-txt break-words line-clamp-2" title={entry.description}>{entry.description}</p>
                        <p class="text-2xs text-txt-muted">
                          {entry.action} · <time title={time.toLocaleString()} datetime={entry.timestamp}>{ago}</time>
                        </p>
                      </div>
                    </div>
                  );
                }}
              </For>
            </div>
          </div>
        </Show>

        {/* === Evidence Summary === */}
        <Show when={evidenceByType().length > 0}>
          <div class="space-y-2">
            <h3 class="text-xs font-semibold text-txt-secondary uppercase tracking-wider">Evidence Breakdown</h3>
            <div class="space-y-1">
              <For each={evidenceByType()}>
                {([type, count]) => (
                  <div class="flex items-center justify-between px-2 py-1 bg-bg-secondary rounded text-xs">
                    <span class="font-medium text-txt">{type}</span>
                    <span class="text-txt-muted">{count} file{count !== 1 ? "s" : ""}</span>
                  </div>
                )}
              </For>
              <div class="flex items-center justify-between px-2 py-1 text-xs text-txt-muted">
                <span>Total Size</span>
                <span class="font-medium text-txt">{formatBytes(totalEvidenceSize())}</span>
              </div>
            </div>
          </div>
        </Show>

        {/* === Current User === */}
        <div class="flex items-center gap-2 px-2 py-1.5 bg-bg-secondary rounded text-xs">
          <HiOutlineUser class="w-3.5 h-3.5 text-accent" />
          <span class="text-txt-muted">User:</span>
          <span class="font-medium text-txt">{currentUser()}</span>
          <Show when={userCount() > 1}>
            <span class="text-txt-muted ml-auto">({userCount()} total)</span>
          </Show>
        </div>

        {/* === DB Stats (if available) === */}
        <Show when={dbStats()}>
          {(stats) => (
            <details class="space-y-2">
              <summary class="text-xs font-semibold text-txt-secondary cursor-pointer">Database diagnostics</summary>
              <div class="grid grid-cols-2 gap-1 text-2xs">
                <div class="flex justify-between px-2 py-1 bg-bg-secondary rounded">
                  <span class="text-txt-muted">Schema</span>
                  <span class="text-txt">v{stats().schemaVersion}</span>
                </div>
                <div class="flex justify-between px-2 py-1 bg-bg-secondary rounded">
                  <span class="text-txt-muted">Size</span>
                  <span class="text-txt">{formatBytes(stats().dbSizeBytes)}</span>
                </div>
                <div class="flex justify-between px-2 py-1 bg-bg-secondary rounded">
                  <span class="text-txt-muted">Activities</span>
                  <span class="text-txt">{stats().totalActivities}</span>
                </div>
                <div class="flex justify-between px-2 py-1 bg-bg-secondary rounded">
                  <span class="text-txt-muted">COC Items</span>
                  <span class="text-txt">{stats().totalCocItems}</span>
                </div>
                <div class="flex justify-between px-2 py-1 bg-bg-secondary rounded">
                  <span class="text-txt-muted">WAL</span>
                  <span class="text-txt">{stats().walExists ? formatBytes(stats().walSizeBytes) : "clear"}</span>
                </div>
                <div class="flex justify-between px-2 py-1 bg-bg-secondary rounded">
                  <span class="text-txt-muted">Checkpoint</span>
                  <span class="text-txt">{walHealthLabel()}</span>
                </div>
              </div>
              <Show when={stats().lastWalCheckpoint}>
                {(checkpoint) => (
                  <div class="px-2 py-1.5 bg-bg-secondary rounded text-2xs text-txt-muted">
                    Last {checkpoint().mode} checkpoint · {checkpoint().checkpointedPages}/{checkpoint().logPages} pages · {new Date(checkpoint().completedAt).toLocaleTimeString()}
                  </div>
                )}
              </Show>
            </details>
          )}
        </Show>
      </Show>
    </div>
  );
};
