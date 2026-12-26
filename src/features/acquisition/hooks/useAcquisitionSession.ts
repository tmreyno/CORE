// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * useAcquisitionSession — Manages a lightweight .acquisition.json session file
 * for the Acquire edition. Replaces the .cffx + .ffxdb project system.
 *
 * Lifecycle: create() / load() / close()
 * Mutations: addAcquisition(), updateAcquisition(), addCollection(), etc.
 * Persistence: auto-save on every mutation via write_text_file.
 */

import { createSignal, type Accessor } from "solid-js";
import * as commonNative from "@/api/native";
import * as native from "@/features/acquisition/api/native";
import { logger } from "@/utils/logger";
import { addRecentProject } from "@/features/settings/components/preferences";
import { getBasename } from "@/utils/pathUtils";
import { recheckManifest, requireManifest } from "../api/acquisitionManifest";
import { isTauri } from "@/utils/platform";
import type {
  AcquisitionSession,
  SessionAcquisitionRecord,
  SessionActivityEntry,
} from "@/types/acquisitionSession";
import {
  createEmptySession,
  ACQUISITION_SESSION_EXTENSION,
} from "@/types/acquisitionSession";

const log = logger.scope("AcqSession");

// =============================================================================
// Hook interface
// =============================================================================

interface AcquisitionSessionManager {
  // State
  session: Accessor<AcquisitionSession | null>;
  sessionPath: Accessor<string>;
  hasSession: Accessor<boolean>;

  // Derived
  caseNumber: Accessor<string>;
  examiner: Accessor<string>;
  projectName: Accessor<string>;
  outputFolder: Accessor<string>;
  evidenceFolder: Accessor<string>;

  // Lifecycle
  create: (opts: CreateSessionOpts) => Promise<void>;
  load: (path: string) => Promise<void>;
  loadParsed: (parsed: AcquisitionSession, path: string) => void;
  close: () => void;

  // Mutations — all auto-save
  addAcquisition: (record: SessionAcquisitionRecord) => void;
  updateAcquisition: (id: string, updates: Partial<SessionAcquisitionRecord>) => void;
  addActivity: (entry: Omit<SessionActivityEntry, "id" | "timestamp">) => void;
}

export interface CreateSessionOpts {
  caseNumber: string;
  examiner: string;
  outputFolder: string;
  organization?: string;
  caseName?: string;
}

// =============================================================================
// Hook
// =============================================================================

export function useAcquisitionSession(): AcquisitionSessionManager {
  let generation = 0;
  const [session, setSession] = createSignal<AcquisitionSession | null>(null);
  const [sessionPath, setSessionPath] = createSignal("");

  // Derived accessors
  const hasSession = () => session() !== null;
  const caseNumber = () => session()?.caseNumber ?? "";
  const examiner = () => session()?.examiner ?? "";
  const outputFolder = () => session()?.outputFolder ?? "";
  const evidenceFolder = () => session()?.evidenceFolder ?? "";

  const projectName = () => {
    const s = session();
    if (!s) return "";
    if (s.caseName) return s.caseName;
    if (s.caseNumber) return `Case ${s.caseNumber}`;
    return "Acquisition Session";
  };

  // ─── Persistence ──────────────────────────────────────────────────────

  /** Debounced save — coalesces rapid mutations */
  let saveTimer: ReturnType<typeof setTimeout> | null = null;

  let writes = Promise.resolve();
  function persist(): Promise<void> {
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = null;
    const s = session();
    const path = sessionPath();
    if (!s || !path || !isTauri) return Promise.resolve();
    const updated = { ...s, modifiedAt: new Date().toISOString() };
    setSession(updated);
    const content = JSON.stringify(updated, null, 2);
    const write = writes.then(() => commonNative.writeTextFile<void>({ path, content }));
    writes = write.catch((err) => log.warn("Session save failed:", err));
    return write;
  }

  function scheduleSave(): void {
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => { void persist().catch(() => {}); }, 300);
  }

  // ─── Lifecycle ────────────────────────────────────────────────────────

  async function create(opts: CreateSessionOpts): Promise<void> {
    const t0 = performance.now();
    log.info(`create() called for case=${opts.caseNumber}`);

    const fileName = buildSessionFileName(opts.caseNumber);
    const filePath = `${opts.outputFolder}/${fileName}`;

    const newSession = createEmptySession({
      caseNumber: opts.caseNumber,
      examiner: opts.examiner,
      outputFolder: opts.outputFolder,
      sessionFilePath: filePath,
      organization: opts.organization,
      caseName: opts.caseName,
    });

    if (isTauri) {
      // Gather system info at session creation
      try {
        log.info(`invoke get_hostname (+${(performance.now() - t0).toFixed(0)}ms)`);
        const hostname = await commonNative.getHostname().catch(() => "");
        log.info(`get_hostname done (+${(performance.now() - t0).toFixed(0)}ms)`);
        const username = await commonNative.getCurrentUsername().catch(() => "");
        log.info(`get_current_username done (+${(performance.now() - t0).toFixed(0)}ms)`);
        newSession.system.hostname = hostname;
        newSession.system.username = username;
      } catch (e) {
        log.warn("Failed to gather system info:", e);
      }
    }

    log.info(`setSession() (+${(performance.now() - t0).toFixed(0)}ms)`);
    generation++;
    setSession(newSession);
    setSessionPath(filePath);
    log.info(`signals updated (+${(performance.now() - t0).toFixed(0)}ms)`);

    if (isTauri) {
      // Write initial file
      const json = JSON.stringify(newSession, null, 2);
      log.info(`invoke write_text_file (+${(performance.now() - t0).toFixed(0)}ms)`);
      await commonNative.writeTextFile({ path: filePath, content: json });
      log.info(`write_text_file done (+${(performance.now() - t0).toFixed(0)}ms)`);
    } else {
      log.info("Browser preview acquisition session created in memory");
    }
    addRecentProject(filePath, opts.caseName || opts.caseNumber || getBasename(filePath));

    log.info(`Session created: ${filePath} (total=${(performance.now() - t0).toFixed(0)}ms)`);
    addActivity({ action: "session_created", description: `Session created for case ${opts.caseNumber}` });
  }

  async function load(path: string): Promise<void> {
    const content = await native.readTextFile({ path });
    const parsed = JSON.parse(content) as AcquisitionSession;
    loadParsed(parsed, path);
  }

  function loadParsed(parsed: AcquisitionSession, path: string): void {
    // Basic validation
    if (!parsed.version || !parsed.caseNumber) {
      throw new Error("Invalid acquisition session file");
    }

    if (new Set(parsed.acquisitions.map(item => item.id)).size !== parsed.acquisitions.length) {
      throw new Error("Duplicate acquisition IDs in session");
    }
    const current = ++generation;
    setSession({
      ...parsed,
      acquisitions: parsed.acquisitions.map((item) => {
        if (item.status === "in_progress") {
          return { ...item, status: "failed" as const, verified: false,
            error: "Interrupted acquisition. Preserve any output and verify independently or reacquire." };
        }
        if (item.type === "e01" || item.type === "raw") {
          const historical = item.status === "completed" && (item.verifiedAtAcquisition ?? item.verified) === true;
          return { ...item, verifiedAtAcquisition: historical, verified: false, integrityCheckedAt: undefined,
            integrityError: historical && !item.manifest ? "No manifest receipt available" : undefined };
        }
        return { ...item, verified: item.status === "completed" && item.verified === true };
      }),
    });
    setSessionPath(path);
    addRecentProject(path, parsed.caseName || parsed.caseNumber || getBasename(path));
    log.info(`Session loaded: ${path}`);
    addActivity({ action: "session_loaded", description: `Session loaded from ${path}` });
    if (isTauri) void recheckLoadedImages(current);
  }

  async function recheckLoadedImages(current: number) {
    for (const item of session()?.acquisitions ?? []) {
      if (current !== generation) return;
      if ((item.type !== "e01" && item.type !== "raw") || item.status !== "completed" ||
          !item.verifiedAtAcquisition || !item.manifest) continue;
      let failure: string | undefined;
      try {
        const receipt = requireManifest(item.manifest, true);
        const ext = item.type === "raw" ? /\.dd$/i : /\.ex?01$/i;
        if (!ext.test(item.outputPath) || item.outputPath.replace(ext, ".core-manifest.json") !== receipt.path) {
          throw new Error("Manifest path differs from acquisition output");
        }
        const checked = await recheckManifest(receipt.path, receipt.sha256);
        if (checked.acquisitionId !== receipt.acquisitionId || checked.segmentCount !== receipt.segmentCount) {
          throw new Error("Manifest differs from session receipt");
        }
      } catch (err) {
        failure = String(err) || "Integrity check failed";
      }
      if (current !== generation) return;
      updateAcquisition(item.id, { verified: !failure, integrityCheckedAt: new Date().toISOString(), integrityError: failure });
      addActivity({ action: failure ? "manifest_failed" : "manifest_checked",
        description: item.outputPath + " — " + (failure || "Files match recorded manifest " + item.manifest.sha256) });
    }
  }

  function close(): void {
    if (saveTimer) void persist().catch(() => {});
    generation++;
    setSession(null);
    setSessionPath("");
    log.info("Session closed");
  }

  // ─── Mutations ────────────────────────────────────────────────────────

  function addAcquisition(record: SessionAcquisitionRecord): Promise<void> {
    setSession((prev) => {
      if (!prev) return prev;
      return { ...prev, acquisitions: [...prev.acquisitions, record] };
    });
    return persist();
  }

  function updateAcquisition(id: string, updates: Partial<SessionAcquisitionRecord>): void {
    setSession((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        acquisitions: prev.acquisitions.map((a) =>
          a.id === id ? { ...a, ...updates } : a,
        ),
      };
    });
    scheduleSave();
  }

  function addActivity(entry: Omit<SessionActivityEntry, "id" | "timestamp">): void {
    const fullEntry: SessionActivityEntry = {
      id: `act-${Date.now()}-${Math.random().toString(36).substring(2, 6)}`,
      timestamp: new Date().toISOString(),
      ...entry,
    };
    setSession((prev) => {
      if (!prev) return prev;
      return { ...prev, activity: [...prev.activity, fullEntry] };
    });
    scheduleSave();
  }

  return {
    session,
    sessionPath,
    hasSession,
    caseNumber,
    examiner,
    projectName,
    outputFolder,
    evidenceFolder,
    create,
    load,
    loadParsed,
    close,
    addAcquisition,
    updateAcquisition,
    addActivity,
  };
}

// =============================================================================
// Helpers
// =============================================================================

function buildSessionFileName(caseNumber: string): string {
  const safe = caseNumber.replace(/[^a-zA-Z0-9._-]/g, "_") || "session";
  const date = new Date().toISOString().slice(0, 10); // YYYY-MM-DD
  return `${safe}_${date}${ACQUISITION_SESSION_EXTENSION}`;
}
