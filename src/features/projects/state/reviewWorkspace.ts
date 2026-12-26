import type { SavedSearch, SearchFilter } from "@/features/search/types";
import type { EntryViewMode } from "@/features/viewers/components/container-viewer/types";

export type Position = { top: number; left: number; bytes: number };
export type SearchResume = {
  query: string;
  filters: SearchFilter;
  saved?: { projectId: string; items: SavedSearch[] };
  resultId?: string;
  pages?: { start: number; cursor?: string }[];
  scroll: number;
  expanded: boolean;
};
export interface ReviewWorkspace {
  version: 1;
  integrity?: import("@/features/integrity/integrity").IntegritySnapshot;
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

const matchModes = ["standard", "wholeWord", "substring", "phrase", "wildcard", "regex"];
const flags = ["includeDirs", "includeHidden", "searchContent", "caseSensitive", "contentOnly", "useRegex"] as const;

// Reject a damaged saved scope as a whole. Ignoring a malformed filter could
// silently turn a search of one image into a search of the entire project.
function readFilters(f: SearchFilter): SearchFilter | undefined {
  if (!f || typeof f !== "object" || Array.isArray(f) ||
      (f.source !== undefined && f.source !== "evidence" && f.source !== "records") ||
      (f.containerPath !== undefined && (typeof f.containerPath !== "string" || !f.containerPath.trim())) ||
      (f.matchMode !== undefined && !matchModes.includes(f.matchMode)) ||
      flags.some(k => f[k] !== undefined && typeof f[k] !== "boolean") ||
      (f.fileTypes !== undefined && (!Array.isArray(f.fileTypes) || f.fileTypes.some(s => typeof s !== "string")))) return;
  const filters = { ...f };
  if (f.sizeRange !== undefined) {
    if (!f.sizeRange || typeof f.sizeRange !== "object" || Array.isArray(f.sizeRange) ||
        [f.sizeRange.min, f.sizeRange.max].some(n => n !== undefined && (!Number.isSafeInteger(n) || n < 0))) return;
  }
  if (f.dateRange !== undefined) {
    if (!f.dateRange || typeof f.dateRange !== "object" || Array.isArray(f.dateRange)) return;
    const { start, end } = f.dateRange;
    if ([start, end].some(d => d !== undefined &&
      ((typeof d !== "string" && !(d instanceof Date)) || !Number.isFinite(new Date(d).getTime())))) return;
    filters.dateRange = { start: start === undefined ? undefined : new Date(start), end: end === undefined ? undefined : new Date(end) };
  }
  return filters;
}

export function readSavedSearches(value: unknown): SavedSearch[] {
  if (!Array.isArray(value)) return [];
  const searches: SavedSearch[] = [];
  const ids = new Set<string>();
  for (const item of value) {
    if (!item || typeof item.id !== "string" || !item.id || ids.has(item.id) ||
        typeof item.name !== "string" || typeof item.query !== "string" || !item.query.trim() ||
        (typeof item.createdAt !== "string" && !(item.createdAt instanceof Date))) continue;
    const createdAt = new Date(item.createdAt);
    if (!Number.isFinite(createdAt.getTime())) continue;
    const filters = readFilters(item.filters);
    if (!filters) continue;
    ids.add(item.id);
    searches.push({ id: item.id, name: item.name, query: item.query, createdAt, filters });
  }
  return searches;
}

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
    // A corrupt active scope cannot be safely replayed. Keep independently
    // validated saved searches available without running the damaged query.
    const filters = readFilters(s.filters === undefined ? {} : s.filters);
    search = {
      query: filters ? s.query : "",
      filters: filters ?? {},
      saved: s.saved === undefined ? undefined : {
        projectId: safeString(s.saved?.projectId), items: readSavedSearches(s.saved?.items),
      },
      scroll: filters ? coordinate(s.scroll) : 0,
      expanded: s.expanded === true,
      resultId: filters ? safeString(s.resultId) : "",
      pages: filters && Array.isArray(s.pages)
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
    integrity: raw.integrity,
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
export function sourceKey(file: import("@/types").DiscoveredFile) {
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
