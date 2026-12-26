import { createContext, createSignal } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import type { DiscoveredFile } from "../../types";
import { validHashInstant } from "../../types/hash";

export interface SegmentInventory {
  expected: number | null;
  available: number;
  issues: string[];
  parts: { number: number; path: string; size: number | null; issue: string | null }[];
  fingerprint: string;
}
export interface EmbeddedFailure {
  path: string;
  itemAddr: number;
  dataAddr: number;
  size: number;
  reason: string;
  segment: number | null;
  physicalOffset: number | null;
  logicalOffset: number | null;
  fileOffset: number | null;
}
export interface EmbeddedResult {
  matched: number;
  mismatched: number;
  noDigest: number;
  unreadable: number;
  md5Checked: number;
  sha1Checked: number;
  examples: string[];
  readErrors: string[];
  failures?: EmbeddedFailure[];
}
export const sourceRoles = ["Unspecified", "Original", "Working copy", "Reconstruction"] as const;
export type SourceRole = (typeof sourceRoles)[number];

interface RecordOfCheck {
  at: string;
  fingerprint: string;
  result?: EmbeddedResult;
  error?: string;
}
interface SavedSource {
  path: string;
  role?: SourceRole;
  check?: RecordOfCheck;
}
export interface IntegritySnapshot {
  sources: SavedSource[];
  showing?: boolean;
  selected?: string;
}
interface SourceState extends SavedSource {
  inventory?: SegmentInventory;
  checkedAt?: string;
  scanError?: string;
  scanning?: boolean;
  verifying?: boolean;
  hashing?: boolean;
  hashError?: string;
  historical?: boolean;
  changedSinceScan?: boolean;
}

const uint = (n: unknown): n is number => Number.isSafeInteger(n) && Number(n) >= 0;
const safeText = (s: unknown, limit = 4096): s is string => typeof s === "string" && s.length <= limit;
const numbers = ["matched", "mismatched", "noDigest", "unreadable", "md5Checked", "sha1Checked"] as const;
const MAX_DETAILS = 512;

// Project data is historical display material. Never pass a restored file
// address to an evidence reader. Only live native results can open an item.
function readCheck(row?: RecordOfCheck): RecordOfCheck | undefined {
  if (!row || !safeText(row.at, 64) || !validHashInstant(row.at) || !safeText(row.fingerprint, 512)) return;
  const { at, fingerprint, result: r } = row;
  if (safeText(row.error) && row.error) return { at, fingerprint, error: row.error };
  if (
    !r ||
    !fingerprint ||
    !numbers.every((k) => uint(r[k])) ||
    !Array.isArray(r.examples) ||
    !Array.isArray(r.readErrors)
  )
    return;
  const failures: EmbeddedFailure[] = [];
  if (Array.isArray(r.failures)) {
    for (const f of r.failures.slice(0, Math.min(MAX_DETAILS, r.unreadable))) {
      if (!f || !safeText(f.path) || !safeText(f.reason)) continue;
      const { path, reason, segment, physicalOffset, logicalOffset, fileOffset } = f;
      if ([segment, physicalOffset, logicalOffset, fileOffset].some((n) => n !== null && !uint(n))) continue;
      failures.push({
        path,
        reason,
        segment,
        physicalOffset,
        logicalOffset,
        fileOffset,
        itemAddr: 0,
        dataAddr: 0,
        size: 0,
      });
    }
  }
  const strings = (items: string[]) => items.slice(0, MAX_DETAILS).filter((s) => safeText(s));
  return {
    at,
    fingerprint,
    result: {
      matched: r.matched,
      mismatched: r.mismatched,
      noDigest: r.noDigest,
      unreadable: r.unreadable,
      md5Checked: r.md5Checked,
      sha1Checked: r.sha1Checked,
      examples: strings(r.examples),
      failures,
      readErrors: failures.length ? [] : strings(r.readErrors),
    },
  };
}

export const supportsParts = (path: string) => /\.(?:e01|ad1)$/i.test(path);
export const errorText = (e: unknown) =>
  String(e)
    .replace(/^Incomplete \((.*)\)$/i, "$1")
    .slice(0, 4096) || "Check failed";
export const partIssue = (v: SegmentInventory) =>
  !!(
    v.issues.length ||
    !v.available ||
    v.expected == null ||
    v.available !== v.expected ||
    v.parts.some((p) => p.issue || p.size == null)
  );
export function inventoryChanged(s: SourceState) {
  return !!(s.inventory && s.check?.fingerprint && s.inventory.fingerprint !== s.check.fingerprint);
}

interface Dependencies {
  files: () => DiscoveredFile[];
  changed: () => void;
  invalidate: (path: string) => void;
  audit: (path: string, description: string) => void;
  blocked: () => boolean;
}

export function createIntegrityReview(deps: Dependencies) {
  const [rows, setRows] = createSignal(new Map<string, SourceState>());
  const [showing, setShowing] = createSignal(false);
  const [selected, setSelected] = createSignal<string>();
  const [failureQuery, setFailureQuery] = createSignal("");
  const [running, setRunning] = createSignal<string>();
  const [refreshing, setRefreshing] = createSignal(false);
  let generation = 0;
  const scans = new Map<string, Promise<SegmentInventory | undefined>>();
  const get = (path: string): SourceState => rows().get(path) ?? { path };
  const patch = (path: string, change: Partial<SourceState>) => {
    setRows((current) => new Map(current).set(path, { ...current.get(path), path, ...change }));
  };
  const registered = (path: string) => deps.files().some((file) => file.path === path);
  const active = (id: number, path: string) => id === generation && registered(path);
  function restore(saved?: IntegritySnapshot) {
    generation++;
    scans.clear();
    setFailureQuery("");
    setRunning(undefined);
    setRefreshing(false);
    setShowing(saved?.showing === true);
    setSelected(safeText(saved?.selected) ? saved.selected : undefined);
    const next = new Map<string, SourceState>();
    if (Array.isArray(saved?.sources))
      for (const row of saved.sources) {
        if (!row || !safeText(row.path) || next.has(row.path)) continue;
        const check = readCheck(row.check);
        const role = sourceRoles.includes(row.role as SourceRole) ? row.role : undefined;
        if (role || check) next.set(row.path, { path: row.path, role, check, historical: !!check });
      }
    setRows(next);
  }
  function snapshot(): IntegritySnapshot | undefined {
    const sources: SavedSource[] = [];
    for (const { path, role, check } of rows().values()) {
      if (!role && !check) continue;
      // Keep bounded evidence details only once and omit native handles.
      sources.push({ path, role, check: readCheck(check) });
    }
    if (sources.length || showing()) return { sources, showing: showing(), selected: selected() };
  }
  function navigate(on: boolean, path?: string, issue = "") {
    setFailureQuery(issue);
    setShowing(on);
    setSelected(on ? path : undefined);
    deps.changed();
  }
  function designate(path: string, role: SourceRole) {
    if (!registered(path) || !sourceRoles.includes(role)) return;
    patch(path, { role: role === "Unspecified" ? undefined : role });
    deps.audit(path, "Evidence role set to " + role);
    deps.changed();
  }
  function scan(path: string): Promise<SegmentInventory | undefined> {
    const pending = scans.get(path);
    if (pending) return pending;
    if (!supportsParts(path) || !registered(path)) return Promise.resolve(undefined);
    const id = generation;
    patch(path, { scanning: true, scanError: undefined });
    const job = (async () => {
      try {
        const inventory = await invoke<SegmentInventory>("evidence_segment_inventory", { path });
        if (!active(id, path)) return;
        if (!inventory?.fingerprint) throw new Error("Could not identify the segment set.");
        const earlier = get(path).inventory;
        const changed = !!earlier && earlier.fingerprint !== inventory.fingerprint;
        if (changed || partIssue(inventory)) deps.invalidate(path);
        patch(path, {
          inventory,
          checkedAt: new Date().toISOString(),
          changedSinceScan: changed || get(path).changedSinceScan,
        });
        return inventory;
      } catch (e) {
        if (active(id, path)) {
          deps.invalidate(path);
          patch(path, { inventory: undefined, scanError: errorText(e), checkedAt: new Date().toISOString() });
        }
      } finally {
        if (id === generation) {
          scans.delete(path);
          patch(path, { scanning: false });
        }
      }
    })();
    scans.set(path, job);
    return job;
  }
  async function refresh() {
    if (refreshing()) return;
    const id = generation;
    setRefreshing(true);
    const files = deps.files().filter((f) => supportsParts(f.path));
    let next = 0;
    const worker = async () => {
      while (id === generation && next < files.length) await scan(files[next++].path);
    };
    try {
      await Promise.all([worker(), worker()]);
    } finally {
      if (id === generation) setRefreshing(false);
    }
  }
  async function verify(path: string) {
    if (running() || deps.blocked() || !registered(path) || !/\.ad1$/i.test(path)) return;
    const id = generation;
    setRunning(path);
    patch(path, { verifying: true });
    let fingerprint = "";
    try {
      const before = await scan(path);
      if (!active(id, path)) return;
      if (!before || partIssue(before))
        throw new Error(get(path).scanError || "Check the segment list and restore the complete set first.");
      fingerprint = before.fingerprint;
      const result = await invoke<EmbeddedResult>("ad1_verify_embedded", { path });
      if (!active(id, path)) return;
      const after = await scan(path);
      if (!active(id, path)) return;
      if (!after || partIssue(after) || after.fingerprint !== fingerprint)
        throw new Error(
          "The segment set changed or became unavailable during verification. Check the source and retry.",
        );
      patch(path, { historical: false, check: { at: new Date().toISOString(), fingerprint, result } });
      deps.audit(
        path,
        `Embedded files checked · ${result.matched} matched · ${result.mismatched} mismatched · ${result.unreadable} unreadable · ${result.noDigest} without digest`,
      );
      deps.changed();
    } catch (e) {
      if (active(id, path)) {
        const error = errorText(e);
        patch(path, { historical: false, check: { at: new Date().toISOString(), fingerprint, error } });
        deps.audit(path, "Embedded check incomplete · " + error);
        deps.changed();
      }
    } finally {
      if (id === generation) {
        setRunning(undefined);
        patch(path, { verifying: false });
      }
    }
  }
  async function verifyHash(
    path: string,
    compute: (beforePublish: () => Promise<void>) => Promise<string | undefined>,
  ) {
    if (running() || deps.blocked() || !registered(path)) return;
    const id = generation;
    setRunning(path);
    patch(path, { hashing: true, hashError: undefined });
    try {
      const before = supportsParts(path) ? await scan(path) : undefined;
      if (!active(id, path)) return;
      if (supportsParts(path) && (!before || partIssue(before)))
        throw new Error("Restore the complete segment set before verification.");
      // Check again *before* the hash manager publishes a digest to history,
      // audit, or the project database. A later UI invalidation would be too late.
      const digest = await compute(async () => {
        const requireOwner = () => {
          if (!active(id, path)) throw new Error("The evidence or project changed during hashing.");
        };
        requireOwner();
        if (!before) return;
        const after = await scan(path);
        requireOwner();
        if (!after || before.fingerprint !== after.fingerprint || partIssue(after)) {
          deps.invalidate(path);
          throw new Error("The segment inventory changed during hashing. Check the evidence and retry.");
        }
      });
      if (!active(id, path) || !digest) return;
      patch(path, { changedSinceScan: false });
      deps.changed();
    } catch (err) {
      if (active(id, path)) patch(path, { hashError: errorText(err) });
    } finally {
      if (id === generation) {
        setRunning(undefined);
        patch(path, { hashing: false });
      }
    }
  }
  return {
    get,
    restore,
    snapshot,
    showing,
    selected,
    failureQuery,
    navigate,
    designate,
    scan,
    refresh,
    refreshing,
    verify,
    verifyHash,
    running,
    blocked: deps.blocked,
  };
}
export type IntegrityReview = ReturnType<typeof createIntegrityReview>;
export const IntegrityContext = createContext<IntegrityReview>();
