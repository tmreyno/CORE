import type { SearchFilter } from "@/features/search/types";
import type { EntryViewMode } from "@/features/viewers/components/container-viewer/types";

export type Position = { top: number; left: number; bytes: number };
export type SearchResume = {
  query: string;
  filters: SearchFilter;
  resultId?: string;
  pages?: { start: number; cursor?: string }[];
  scroll: number;
  expanded: boolean;
};
export interface ReviewWorkspace {
  version: 1;
  viewerPositions?: [
    string,
    import("@/features/workspace/components/investigation/viewerMemory").ViewPosition,
  ][];
  fileReviews?: import("@/features/workspace/components/investigation/Workspace").ReviewFile[];
  layout?: import("@/features/workspace/components/investigation/Workspace").Layout;
  presets?: Partial<
    Record<
      import("@/features/workspace/components/investigation/Workspace").Layout,
      import("@/features/workspace/components/investigation/Workspace").SavedLayout
    >
  >;
  center?: "viewer" | "dashboard" | "reports";
  timeline?: boolean;
  panelMode: "tabs" | "unified";
  findingsTab: "all" | "bookmarks" | "notes";
  pendingOnly: boolean;
  findingsFilter: string;
  modes: [string, EntryViewMode][];
  positions: [string, Position][];
  search?: SearchResume;
  lastResult: string;
  reviewedSources: string[];
}

const safeString = (s: unknown) => (typeof s === "string" ? s : "");
const coordinate = (n: unknown) =>
  typeof n === "number" && Number.isFinite(n) && n > 0 ? n : 0;

// Project manifests can come from other versions or incomplete saves. Restore
// only display state. Search results are always recomputed against this case.
export function readWorkspace(ui: unknown): ReviewWorkspace | undefined {
  const raw = (ui as { review_workspace?: ReviewWorkspace } | undefined)
    ?.review_workspace;
  if (raw?.version !== 1) return;
  const positions: ReviewWorkspace["positions"] = [];
  if (Array.isArray(raw.positions))
    for (const pair of raw.positions.slice(-100)) {
      if (!Array.isArray(pair) || typeof pair[0] !== "string" || !pair[1])
        continue;
      const { top, left, bytes } = pair[1];
      positions.push([
        pair[0],
        {
          top: coordinate(top),
          left: coordinate(left),
          bytes: Math.min(4194304, coordinate(bytes)),
        },
      ]);
    }
  const modes: ReviewWorkspace["modes"] = [];
  if (Array.isArray(raw.modes))
    for (const pair of raw.modes) {
      if (
        Array.isArray(pair) &&
        typeof pair[0] === "string" &&
        ["auto", "text", "hex", "document", "preview"].includes(pair[1])
      )
        modes.push([pair[0], pair[1]]);
    }
  const s = raw.search;
  let search: SearchResume | undefined;
  if (typeof s?.query === "string") {
    const f = s.filters ?? {};
    const filters: SearchFilter = {};
    if (f.source === "records" || f.source === "evidence")
      filters.source = f.source;
    if (typeof f.containerPath === "string" && f.containerPath)
      filters.containerPath = f.containerPath;
    for (const key of [
      "includeDirs",
      "includeHidden",
      "searchContent",
      "caseSensitive",
      "contentOnly",
      "useRegex",
    ] as const)
      if (typeof f[key] === "boolean") filters[key] = f[key];
    if (["standard", "wholeWord", "substring", "phrase", "wildcard", "regex"].includes(f.matchMode ?? ""))
      filters.matchMode = f.matchMode;
    if (Array.isArray(f.fileTypes) && f.fileTypes.every((value: unknown) => typeof value === "string"))
      filters.fileTypes = f.fileTypes;
    if (f.sizeRange && typeof f.sizeRange === "object")
      filters.sizeRange = { min: Number.isSafeInteger(f.sizeRange.min) ? f.sizeRange.min : undefined,
        max: Number.isSafeInteger(f.sizeRange.max) ? f.sizeRange.max : undefined };
    search = {
      query: s.query,
      filters,
      scroll: coordinate(s.scroll),
      expanded: s.expanded === true,
      resultId: safeString(s.resultId),
      pages: Array.isArray(s.pages)
        ? s.pages
            .slice(-50)
            .filter(
              (p) => typeof p?.cursor === "string" && p.cursor.length < 8192,
            )
            .map((p) => ({ cursor: p.cursor, start: coordinate(p.start) }))
        : [],
    };
  }
  return {
    version: 1,
    viewerPositions: raw.viewerPositions,
    fileReviews: raw.fileReviews,
    layout: raw.layout,
    presets: raw.presets,
    center: raw.center === "dashboard" || raw.center === "reports" ? raw.center : "viewer",
    timeline: raw.timeline !== false,
    positions,
    modes,
    search,
    panelMode: raw.panelMode === "unified" ? "unified" : "tabs",
    findingsTab:
      raw.findingsTab === "notes" || raw.findingsTab === "bookmarks"
        ? raw.findingsTab
        : "all",
    pendingOnly: raw.pendingOnly === true,
    findingsFilter: safeString(raw.findingsFilter),
    lastResult: safeString(raw.lastResult),
    reviewedSources: Array.isArray(raw.reviewedSources)
      ? raw.reviewedSources.filter((x) => typeof x === "string")
      : [],
  };
}
export function availableSelection(
  paths: readonly string[] | undefined,
  files: readonly { path: string }[],
) {
  const known = new Set(files.map((f) => f.path));
  return new Set(
    (Array.isArray(paths) ? paths : []).filter((p) => known.has(p)),
  );
}

// A review is an investigator decision. It does not imply integrity verification.
export function sourceKey(file: import("../../types").DiscoveredFile) {
  return JSON.stringify([
    file.path,
    file.size,
    file.modified ?? "",
    file.segment_count ?? 1,
  ]);
}

export class TextPositions extends Map<string, Position> {
  constructor(private changed: () => void) {
    super();
  }
  override set(key: string, pos: Position) {
    const previous = this.get(key);
    if (
      previous?.top === pos.top &&
      previous.left === pos.left &&
      previous.bytes === pos.bytes
    )
      return this;
    this.delete(key);
    if (this.size >= 100) this.delete(this.keys().next().value!);
    super.set(key, pos);
    this.changed();
    return this;
  }
}
