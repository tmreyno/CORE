// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Component, Show, createSignal, createMemo, createEffect, onCleanup, type Accessor } from "solid-js";
import { open } from "@tauri-apps/plugin-dialog";
import { HiOutlineCircleStack, HiOutlineFolder, HiOutlineFingerPrint, HiOutlineFolderPlus, HiOutlineDocumentCheck, HiOutlineCog6Tooth, HiOutlineQuestionMarkCircle, HiOutlineCommandLine, HiOutlineServer, HiOutlineExclamationTriangle, HiOutlineShieldExclamation, HiOutlineCheckCircle, HiOutlineComputerDesktop, HiOutlineArchiveBox } from "@/shared/components/icons";
import { APP_NAME } from "@/utils/edition";
import { isTauri } from "@/utils/platform";
import type { PortableConfig } from "@/infrastructure/tauri/portable";
import { checkFullDiskAccess, openFullDiskAccessSettings } from "@/infrastructure/tauri/fda";
import type { FullDiskAccessStatus } from "@/infrastructure/tauri/fda";
import type { DriveInfo } from "../api/drives";
import type { SystemStats } from "@/hooks";
import type { DiscoveredFile, ContainerInfo } from "@/types";
import { getTriageProfiles } from "@/features/triage/api/triage";
import { isPhysicalDevice } from "@/features/export/components/export/PhysicalDevicePicker";
import { RecentProjectsList } from "@/features/projects/components/RecentProjectsList";
import { useAcquisitionRunner, type AcquisitionSessionWriter } from "../hooks/useAcquisitionRunner";
import type { AcquisitionTaskType, AcquisitionTaskConfig } from "../hooks/types";
import { defaultConfig } from "../hooks/types";
import { getPreference } from "@/features/settings/components/preferences";
import type { SelectedSource } from "./dashboardModel";
import { basename } from "./dashboardModel";
import { SelectionPhase } from "./SelectionPhase";
import { ProcessPhase } from "./ProcessPhase";

const BROWSER_DASHBOARD_DESTINATION_MESSAGE =
  "Output folder browsing is available in the desktop app.";

// =============================================================================
// Types
// =============================================================================

/** Actions that navigate away from the dashboard (used by AcquireLayout) */
export type AcquireAction =
  | "identify"
  | "physical"
  | "logical"
  | "export"
  | "browse"
  | "verify"
  | "collection"
  | "memory"
  | "triage";


export interface AcquireDashboardProps {
  onAction: (action: AcquireAction) => void;
  onSettings: () => void;
  onHelp: () => void;
  onCommandPalette: () => void;
  onOpenProject: () => void;
  onOpenRecentProject?: (path: string) => void;
  onNewProject: () => void;
  projectName: Accessor<string | undefined>;
  hasProject: Accessor<boolean>;
  evidenceCount: Accessor<number>;
  isPortable: () => boolean;
  portableConfig: () => PortableConfig | null;
  onQuickVerify?: () => void;
  onViewCollection?: (collectionId: string) => void;
  /** Evidence item folder for output destination */
  evidenceItemFolder?: Accessor<string>;
  /** Fallback destination from project exports_path */
  initialDestination?: string;
  /** System context for evidence records */
  initialSystemStats?: SystemStats | null;
  initialDrives?: DriveInfo[];
  /** Case metadata */
  caseNumber?: Accessor<string | undefined>;
  examinerName?: Accessor<string | undefined>;
  /** Evidence data for inline collection panels */
  discoveredFiles?: Accessor<DiscoveredFile[]>;
  fileInfoMap?: Accessor<Map<string, ContainerInfo>>;
  /** Called when acquisition complete - register output */
  onExportComplete?: (destination: string) => void;
  /** Session writer for Acquire edition (replaces DB sync) */
  sessionWriter?: AcquisitionSessionWriter;
}

// =============================================================================
// Component
// =============================================================================

const AcquireDashboard: Component<AcquireDashboardProps> = (props) => {
  // ── Selection state ──
  const [selectedSources, setSelectedSources] = createSignal<SelectedSource[]>([]);
  const [includeMemory, setIncludeMemory] = createSignal(false);
  const [includeTriage, setIncludeTriage] = createSignal(false);
  const [triageSecrets, setTriageSecrets] = createSignal(true);
  const [triageCategories, setTriageCategories] = createSignal<string[]>([]);

  // ── Full Disk Access detection (macOS) ──
  // Only checks after a project is loaded (system/drive checks happen during
  // project setup). Re-checks periodically + on window focus so the banner
  // updates after the user grants FDA in System Settings.
  // IMPORTANT: The backend TCC probe can block for several seconds per path
  // when access is denied, so we defer the initial check (2s) and use a
  // longer poll interval (30s) to avoid saturating the thread pool.
  const [fdaStatus, setFdaStatus] = createSignal<FullDiskAccessStatus | null>(null);
  const [fdaJustGranted, setFdaJustGranted] = createSignal(false);
  let fdaInterval: ReturnType<typeof setInterval> | undefined;
  let fdaCheckInFlight = false;

  function recheckFda() {
    if (fdaCheckInFlight) return; // prevent concurrent probes
    fdaCheckInFlight = true;
    checkFullDiskAccess()
      .then((status) => {
        const prev = fdaStatus();
        // Detect transition: was denied → now granted
        if (prev && !prev.hasFullDiskAccess && status.hasFullDiskAccess) {
          setFdaJustGranted(true);
          setTimeout(() => setFdaJustGranted(false), 4000);
        }
        setFdaStatus(status);
      })
      .catch(() => {}) // non-macOS or backend unavailable
      .finally(() => { fdaCheckInFlight = false; });
  }

  function handleFdaFocus() { recheckFda(); }

  // Start FDA checks + listeners when a project becomes active
  createEffect(() => {
    if (!props.hasProject()) return;
    if (!isTauri) return;

    // Defer initial check 2s so it doesn't compete with session creation
    // or project setup operations on the Tauri thread pool
    setTimeout(() => recheckFda(), 2000);
    // Poll every 30s while FDA is not granted (each probe can block for
    // seconds when denied, so aggressive polling wastes thread pool time)
    if (!fdaInterval) {
      fdaInterval = setInterval(() => {
        const s = fdaStatus();
        if (!s || !s.hasFullDiskAccess) recheckFda();
      }, 30_000);
    }
    window.addEventListener("focus", handleFdaFocus);
  });

  onCleanup(() => {
    if (fdaInterval) clearInterval(fdaInterval);
    window.removeEventListener("focus", handleFdaFocus);
  });

  // ── Manual destination override (browse button) ──
  const [manualDestination, setManualDestination] = createSignal("");
  const [destinationMessage, setDestinationMessage] = createSignal("");

  // ── Acquisition runner ──
  const effectiveDestination = () =>
    manualDestination() || props.evidenceItemFolder?.() || props.initialDestination || "";

  const runner = useAcquisitionRunner({
    destination: effectiveDestination,
    caseNumber: props.caseNumber,
    examiner: props.examinerName,
    hostname: props.initialSystemStats?.hostname,
    systemModel: props.initialSystemStats?.systemModel,
    systemSerialNumber: props.initialSystemStats?.systemSerialNumber,
    systemManufacturer: props.initialSystemStats?.systemManufacturer,
    osName: props.initialSystemStats?.osName,
    osVersion: props.initialSystemStats?.osVersion,
    sessionWriter: props.sessionWriter,
    onTaskComplete: (task) => {
      if (task.result?.outputPath) {
        props.onExportComplete?.(task.result.outputPath);
      }
    },
  });

  // Load triage profiles when triage is first enabled so we have categories
  let triageProfilesLoaded = false;
  createEffect(() => {
    if (includeTriage() && !triageProfilesLoaded) {
      triageProfilesLoaded = true;
      getTriageProfiles()
        .then(([profiles]) => {
          const full = profiles.find((p) => p.id === "full_triage");
          if (full && full.categories.length > 0) {
            setTriageCategories(full.categories);
          } else if (profiles.length > 0 && profiles[0].categories.length > 0) {
            setTriageCategories(profiles[0].categories);
          }
        })
        .catch(() => {
          // Profiles unavailable — categories stay empty, backend will log warning
        });
    }
  });

  const isIdle = () => runner.phase() === "idle";
  const isRunning = () => runner.phase() === "running";
  const isComplete = () => runner.phase() === "complete";
  const canStart = createMemo(() => {
    if (!props.hasProject()) return false;
    if (isRunning()) return false;
    if (!effectiveDestination()) return false;
    return (
      selectedSources().length > 0 || includeMemory() || includeTriage()
    );
  });

  // ── Drive selection ──
  const selectedPaths = createMemo(() => {
    return new Set(selectedSources().map((s) => s.path));
  });

  /** Build a config from the user's acquisition preferences */
  function prefConfig(): { type: AcquisitionTaskType; config: AcquisitionTaskConfig } {
    const fmt = getPreference("defaultAcquisitionFormat") as AcquisitionTaskType;
    const base = defaultConfig(fmt);
    return {
      type: fmt,
      config: {
        ...base,
        compression: getPreference("defaultAcquisitionCompression") as AcquisitionTaskConfig["compression"],
        segmentSize: getPreference("defaultAcquisitionSegmentMb"),
        hashMd5: getPreference("defaultAcquisitionHashMd5"),
        hashSha1: getPreference("defaultAcquisitionHashSha1"),
        hashSha256: getPreference("defaultAcquisitionHashSha256"),
      },
    };
  }

  function handleDriveSelect(path: string) {
    setSelectedSources((prev) => {
      const exists = prev.find((s) => s.path === path);
      if (exists) return prev.filter((s) => s.path !== path);
      const pref = prefConfig();
      if (isPhysicalDevice(path)) {
        pref.type = "physical";
        pref.config = defaultConfig("physical");
      }
      return [...prev, {
        path,
        label: basename(path),
        type: pref.type,
        config: pref.config,
      }];
    });
  }

  function updateSourceType(path: string, type: AcquisitionTaskType) {
    setSelectedSources((prev) =>
      prev.map((s) =>
        s.path === path
          ? { ...s, type, config: { ...defaultConfig(type), ...s.config } }
          : s,
      ),
    );
  }

  function updateSourceConfig(path: string, updates: Partial<AcquisitionTaskConfig>) {
    setSelectedSources((prev) =>
      prev.map((s) =>
        s.path === path ? { ...s, config: { ...s.config, ...updates } } : s,
      ),
    );
  }

  function removeSource(path: string) {
    setSelectedSources((prev) => prev.filter((s) => s.path !== path));
  }

  // ── Start acquisition ──
  function handleStart() {
    if (!canStart()) return;
    runner.clearTasks();

    // Add memory capture if checked
    if (includeMemory()) {
      runner.addTask("memory", "system", "Live Memory", {
        caseNumber: props.caseNumber?.(),
        examiner: props.examinerName?.(),
      });
    }

    // Add triage if checked
    if (includeTriage()) {
      runner.addTask("triage", "/", "System Triage", {
        triageCategories: triageCategories(),
        scanSecrets: triageSecrets(),
        caseNumber: props.caseNumber?.(),
        examiner: props.examinerName?.(),
      });
    }

    // Add each selected source
    for (const src of selectedSources()) {
      runner.addTask(src.type, src.path, src.label, {
        ...src.config,
        caseNumber: props.caseNumber?.(),
        examiner: props.examinerName?.(),
      });
    }

    runner.start();
  }

  function handleReset() {
    runner.clearTasks();
    setSelectedSources([]);
    setIncludeMemory(false);
    setIncludeTriage(false);
  }

  async function handleBrowseDestination() {
    if (!isTauri) {
      setDestinationMessage(BROWSER_DASHBOARD_DESTINATION_MESSAGE);
      return;
    }

    setDestinationMessage("");
    try {
      const selected = await open({ directory: true, title: "Select output folder" });
      if (selected && typeof selected === "string") {
        setManualDestination(selected);
      }
    } catch { /* user cancelled */ }
  }

  // Portable mode helpers
  const freeSpaceGb = () => {
    const cfg = props.portableConfig();
    if (!cfg) return null;
    return (cfg.freeSpaceBytes / (1024 * 1024 * 1024)).toFixed(1);
  };

  // ── Task counts ──
  const completedCount = createMemo(() =>
    runner.tasks().filter((t) => t.status === "completed").length,
  );
  const failedCount = createMemo(() =>
    runner.tasks().filter((t) => t.status === "failed").length,
  );
  const totalTasks = createMemo(() => runner.tasks().length);

  return (
    <div class="flex flex-col flex-1 min-h-0 overflow-hidden">
      {/* ── Top bar ─────────────────────────────────────────────────── */}
      <header class="flex items-center justify-between px-2.5 py-1 border-b border-border bg-bg-secondary shrink-0" role="banner">
        <div class="flex items-center gap-2">
          <span class="text-xs font-semibold text-txt tracking-tight">{APP_NAME}</span>
          <Show when={props.isPortable()}>
            <div
              class="flex items-center gap-1 px-2 py-0.5 bg-success/10 border border-success/20 rounded"
              title={`Portable mode — data on removable media\n${props.portableConfig()?.dataDir || ""}`}
            >
              <HiOutlineServer class="w-icon-sm h-icon-sm text-success" />
              <span class="text-2xs font-medium text-success">Portable</span>
              <Show when={freeSpaceGb() !== null}>
                <span class="text-2xs text-success/60">{freeSpaceGb()} GB</span>
              </Show>
            </div>
          </Show>
          <Show when={props.hasProject()}>
            <div class="flex items-center gap-1 px-1.5 py-0.5 bg-accent/10 border border-accent/20 rounded">
              <span class="text-2xs font-medium text-accent truncate max-w-[160px]">
                {props.projectName()}
              </span>
              <Show when={props.evidenceCount() > 0}>
                <span class="text-2xs text-accent/70">{props.evidenceCount()} files</span>
              </Show>
            </div>
          </Show>
        </div>

        <div class="flex items-center gap-0.5">
          <Show when={!props.hasProject()}>
            <button class="btn-sm gap-1 mr-1" onClick={props.onNewProject}>New Project</button>
            <button class="btn-sm btn-ghost gap-1 mr-1" onClick={props.onOpenProject}>Open</button>
          </Show>
          <button class="icon-btn-sm" onClick={props.onCommandPalette} title="Command Palette" aria-label="Command Palette">
            <HiOutlineCommandLine class="w-4 h-4" />
          </button>
          <button class="icon-btn-sm" onClick={props.onSettings} title="Settings" aria-label="Settings">
            <HiOutlineCog6Tooth class="w-4 h-4" />
          </button>
          <button class="icon-btn-sm" onClick={props.onHelp} title="Help" aria-label="Help">
            <HiOutlineQuestionMarkCircle class="w-4 h-4" />
          </button>
        </div>
      </header>

      {/* Low space warning */}
      <Show when={props.isPortable() && props.portableConfig()?.hasSufficientSpace === false}>
        <div class="flex items-center gap-1.5 mx-3 mt-0.5 px-2 py-1 bg-warning/10 border border-warning/20 rounded text-warning text-2xs">
          <HiOutlineExclamationTriangle class="w-3.5 h-3.5 shrink-0" />
          <span>Low disk space — {freeSpaceGb()} GB remaining</span>
        </div>
      </Show>

      {/* Full Disk Access status (macOS) */}
      <Show when={fdaJustGranted()}>
        <div class="flex items-center gap-2 mx-3 mt-1 px-3 py-1.5 bg-success/10 border border-success/20 rounded text-success text-xs">
          <HiOutlineCheckCircle class="w-4 h-4 shrink-0" />
          <span>Full Disk Access granted — all protected directories are accessible.</span>
        </div>
      </Show>
      <Show when={fdaStatus() && !fdaStatus()!.hasFullDiskAccess && !fdaJustGranted()}>
        <div class="flex items-center gap-2 mx-3 mt-1 px-3 py-1.5 bg-warning/10 border border-warning/20 rounded text-warning text-xs">
          <HiOutlineShieldExclamation class="w-4 h-4 shrink-0" />
          <span class="flex-1">
            Full Disk Access not granted — triage and acquisition will skip protected directories
            ({fdaStatus()!.blockedPaths.length} blocked).
          </span>
          <button
            class="text-xs text-warning hover:text-warning/80 underline underline-offset-2 px-1 py-0 shrink-0"
            onClick={() => recheckFda()}
          >
            Re-check
          </button>
          <button
            class="text-xs text-warning hover:text-warning/80 underline underline-offset-2 px-1 py-0 shrink-0"
            onClick={() => openFullDiskAccessSettings().catch(() => {})}
          >
            Open Settings
          </button>
        </div>
      </Show>

      {/* ── No project state ────────────────────────────────────────── */}
      <Show when={!props.hasProject()}>
        <div class="flex flex-col items-center justify-center flex-1 gap-3 p-6">
          <div class="flex gap-3">
            <button class="card-interactive flex items-start gap-3 p-3 w-56" onClick={props.onNewProject}>
              <div class="w-8 h-8 rounded-lg flex items-center justify-center bg-accent-soft shrink-0 text-emerald-400">
                <HiOutlineFolderPlus class="w-5 h-5" />
              </div>
              <div class="flex flex-col gap-0.5">
                <h3 class="text-sm font-semibold text-txt">New Project</h3>
                <p class="text-xs text-txt-muted">Create a forensic project to track acquisitions</p>
              </div>
            </button>
            <button class="card-interactive flex items-start gap-3 p-3 w-56" onClick={props.onOpenProject}>
              <div class="w-8 h-8 rounded-lg flex items-center justify-center bg-accent-soft shrink-0 text-blue-400">
                <HiOutlineDocumentCheck class="w-5 h-5" />
              </div>
              <div class="flex flex-col gap-0.5">
                <h3 class="text-sm font-semibold text-txt">Open Project</h3>
                <p class="text-xs text-txt-muted">Resume an existing forensic project</p>
              </div>
            </button>
          </div>
          <Show when={props.onOpenRecentProject && isTauri}>
            <div class="mt-2 max-w-md w-full">
              <RecentProjectsList
                onOpenProject={props.onOpenRecentProject!}
                maxItems={5}
                compact
                pathFilter={(path) => path.toLowerCase().endsWith(".acquisition.json")}
              />
            </div>
          </Show>
        </div>
      </Show>

      {/* ── Main content (project loaded) ───────────────────────────── */}
      <Show when={props.hasProject()}>
        <div class="flex flex-col flex-1 min-h-0 overflow-hidden">
          {/* Compact system summary bar */}
          <Show when={props.initialSystemStats}>
            <div class="flex items-center gap-1.5 px-2.5 py-1 border-b border-border bg-bg-secondary shrink-0 text-2xs text-txt-muted">
              <HiOutlineComputerDesktop class="w-3.5 h-3.5 text-accent shrink-0" />
              <Show when={props.initialSystemStats!.systemModel}>
                <span class="text-2xs text-txt-muted">{props.initialSystemStats!.systemModel}</span>
              </Show>
              <Show when={props.initialSystemStats!.hostname}>
                <span class="text-2xs text-txt-muted">{props.initialSystemStats!.hostname}</span>
              </Show>
              <Show when={props.initialSystemStats!.osName}>
                <span class="text-2xs text-txt-muted">{props.initialSystemStats!.osName}</span>
              </Show>
              <span class="text-2xs text-txt-muted">{props.initialSystemStats!.cpuCores} cores</span>
              <Show when={props.initialSystemStats!.memoryTotal > 0}>
                <span class="text-2xs text-txt-muted">
                  {(props.initialSystemStats!.memoryTotal / (1024 * 1024 * 1024)).toFixed(
                    props.initialSystemStats!.memoryTotal / (1024 * 1024 * 1024) >= 10 ? 0 : 1,
                  )} GB RAM
                </span>
              </Show>
              <span class="text-2xs text-txt-muted">{props.initialDrives?.length ?? 0} volumes</span>
              <div class="flex-1" />
              {/* Inline quick actions */}
              <button class="icon-btn-sm" onClick={() => props.onAction("identify")} title="Identify System">
                <HiOutlineCircleStack class="w-3.5 h-3.5" />
              </button>
              <button class="icon-btn-sm" onClick={() => props.onAction("browse")} title="Browse Evidence">
                <HiOutlineArchiveBox class="w-3.5 h-3.5" />
              </button>
              <Show when={props.onQuickVerify}>
                <button class="icon-btn-sm" onClick={() => props.onQuickVerify?.()} title="Quick Hash File">
                  <HiOutlineFingerPrint class="w-3.5 h-3.5" />
                </button>
              </Show>
              <button class="icon-btn-sm" onClick={() => props.onAction("collection")} title="Evidence Collection">
                <HiOutlineFolder class="w-3.5 h-3.5" />
              </button>
              <button class="icon-btn-sm" onClick={() => props.onAction("verify")} title="Verify Hashes">
                <HiOutlineCheckCircle class="w-3.5 h-3.5" />
              </button>
            </div>
          </Show>

          <div class="flex-1 min-h-0 overflow-y-auto flex flex-col">
            {/* ── Selection Phase ──────────────────────────────────── */}
            <Show when={isIdle()}>
              <SelectionPhase
                selectedSources={selectedSources}
                includeMemory={includeMemory}
                setIncludeMemory={setIncludeMemory}
                includeTriage={includeTriage}
                setIncludeTriage={setIncludeTriage}
                triageSecrets={triageSecrets}
                setTriageSecrets={setTriageSecrets}
                onRemoveSource={removeSource}
                onUpdateType={updateSourceType}
                onUpdateConfig={updateSourceConfig}
                canStart={canStart}
                onStart={handleStart}
                onBrowse={() => props.onAction("browse")}
                onIdentify={() => props.onAction("identify")}
                onQuickVerify={props.onQuickVerify}
                destination={effectiveDestination}
                destinationMessage={destinationMessage}
                onBrowseDestination={handleBrowseDestination}
                onSelectSource={handleDriveSelect}
                selectedPaths={selectedPaths}
                initialDrives={props.initialDrives}
              />
            </Show>

            {/* ── Process Phase (running or complete) ──────────────── */}
            <Show when={isRunning() || isComplete()}>
              <ProcessPhase
                tasks={runner.tasks}
                phase={runner.phase}
                currentTaskId={runner.currentTaskId}
                onCancel={runner.cancel}
                onToggleCollection={runner.toggleCollectionExpanded}
                onReset={handleReset}
                completedCount={completedCount}
                failedCount={failedCount}
                totalTasks={totalTasks}
                caseNumber={props.caseNumber}
                projectName={props.projectName}
                examinerName={props.examinerName}
                discoveredFiles={props.discoveredFiles}
                fileInfoMap={props.fileInfoMap}
              />
            </Show>
          </div>
        </div>
      </Show>
    </div>
  );
};

export default AcquireDashboard;
