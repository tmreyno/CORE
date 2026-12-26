import { createEffect, createMemo, createSignal, For, Show } from "solid-js";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree/types";
import type { DiscoveredFile } from "@/types";
import type {
  ActivityLogEntry,
  ProjectBookmark,
  ProjectNote,
} from "@/types/project";
import { entryTarget, resolveEntry } from "@/features/bookmarks/components/bookmarks/entryTarget";
import { sourceKey } from "@/features/projects/state/reviewWorkspace";
import { getSourceKey } from "@/features/evidence/hooks/useEntrySource";
import { orderTimeline, timelineInstant } from "@/features/timeline/timelineOrder";
import { getBasename } from "@/utils/pathUtils";

export const verdicts = [
  "Pending",
  "Reviewed",
  "Relevant",
  "Excluded",
] as const;
export type Verdict = (typeof verdicts)[number];
/** Keep review choices visible even when the native popup loses focus. */
export function ReviewDecision(props: {
  value: Verdict;
  change: (status: Verdict) => void;
}) {
  return (
    <div role="group" aria-label="File review status"
      class="ml-auto inline-flex flex-wrap items-center gap-0.5 p-0.5 rounded-lg border border-border bg-bg-secondary">
      <For each={verdicts}>{choice =>
        <button type="button" aria-pressed={choice === props.value}
          title={choice === "Pending" ? "Return file to pending review" : "Mark file as " + choice.toLowerCase()}
          class="rounded-md px-2 py-1 focus-visible:outline focus-visible:outline-2 focus-visible:outline-accent"
          classList={{
            "bg-accent/15 text-accent font-semibold": choice === props.value,
            "text-txt-secondary hover:text-txt hover:bg-bg-hover": choice !== props.value,
          }}
          onClick={() => { if (choice !== props.value) props.change(choice); }}>
          {choice}
        </button>
      }</For>
    </div>
  );
}

export type ReviewFile = {
  entry: SelectedEntry;
  status: Verdict;
  source: string;
  at: string;
};
export const layouts = ["Browse", "Examine", "Findings", "Report"] as const;
export type Layout = (typeof layouts)[number];
export type SavedLayout = {
  left: number;
  right: number;
  hideLeft: boolean;
  hideRight: boolean;
  mode: "tabs" | "unified";
};
export function layoutDefaults(layout: Layout): SavedLayout {
  const left = { Browse: 420, Examine: 315, Findings: 450, Report: 340 }[
    layout
  ];
  return {
    left,
    right: 325,
    hideLeft: layout === "Examine",
    hideRight: layout !== "Examine",
    mode: "tabs",
  };
}
export function fileKey(entry: SelectedEntry) {
  return getSourceKey(null, entry) ?? entryTarget(entry).target_path;
}
export function restoreFiles(saved: unknown) {
  const records = new Map<string, ReviewFile>();
  if (Array.isArray(saved))
    for (const item of saved) {
      if (
        !item?.entry ||
        typeof item.entry.containerPath !== "string" ||
        typeof item.source !== "string" ||
        typeof item.at !== "string" ||
        !verdicts.includes(item.status)
      )
        continue;
      const entry = resolveEntry(
        {
          target_path: entryTarget(item.entry).target_path,
          context: { entry: item.entry },
        },
        [{ path: item.entry.containerPath }],
      );
      if (entry)
        records.set(fileKey(entry), {
          entry,
          status: item.status,
          source: item.source,
          at: item.at,
        });
    }
  return records;
}

export function FileReview(props: {
  files: ReviewFile[];
  open: (entry: SelectedEntry) => void;
}) {
  const [filter, setFilter] = createSignal("All");
  const [source, setSource] = createSignal("");
  const [query, setQuery] = createSignal("");
  const [limit, setLimit] = createSignal(40);
  const sources = createMemo(() => [
    ...new Set(props.files.map((f) => f.entry.containerPath)),
  ]);
  const scoped = createMemo(() =>
    props.files.filter((f) => !source() || f.entry.containerPath === source()),
  );
  const matches = createMemo(() =>
    scoped().filter(
      (f) =>
        (filter() === "All" || f.status === filter()) &&
        f.entry.entryPath.toLowerCase().includes(query().trim().toLowerCase()),
    ),
  );
  return (
    <section
      aria-label="File review"
      class="border-t border-border pt-2 space-y-2"
    >
      <h4 class="font-semibold">File review</h4>
      <Show
        when={props.files.length}
        fallback={
          <p class="text-txt-muted">
            Open a file in Evidence to add it to your review list.
          </p>
        }
      >
        <select
          aria-label="Review source"
          class="input w-full"
          value={source()}
          onChange={(e) => setSource(e.currentTarget.value)}
        >
          <option value="">All sources</option>
          <For each={sources()}>
            {(s) => <option value={s}>{getBasename(s)}</option>}
          </For>
        </select>
        <p>
          {scoped().filter((f) => f.status !== "Pending").length} of{" "}
          {scoped().length} opened files assessed
        </p>
        <div class="flex flex-wrap gap-2">
          <For each={["All", ...verdicts]}>
            {(s) => (
              <button
                aria-pressed={filter() === s}
                classList={{ "text-accent underline": filter() === s }}
                onClick={() => {
                  setFilter(s);
                  setLimit(40);
                }}
              >
                {s}{" "}
                {s === "All"
                  ? scoped().length
                  : scoped().filter((f) => f.status === s).length}
              </button>
            )}
          </For>
        </div>
        <input
          type="search"
          aria-label="Filter reviewed files"
          class="input w-full"
          placeholder="Filter by file or folder"
          onInput={(e) => setQuery(e.currentTarget.value)}
        />
        <div class="max-h-52 overflow-auto">
          <For
            each={matches().slice(0, limit())}
            fallback={<p>No files match these filters.</p>}
          >
            {(f) => (
              <button
                class="w-full text-left py-1 hover:bg-bg-panel border-b border-border"
                title={f.entry.entryPath}
                onClick={() => props.open(f.entry)}
              >
                <span class="block text-accent truncate">{f.entry.name}</span>
                <span class="block text-txt-muted truncate">
                  {f.status} · {getBasename(f.entry.containerPath)} ·{" "}
                  {f.entry.entryPath}
                </span>
              </button>
            )}
          </For>
          <Show when={matches().length > limit()}>
            <button class="text-accent" onClick={() => setLimit((n) => n + 40)}>
              Show more
            </button>
          </Show>
        </div>
      </Show>
    </section>
  );
}
type Item = ProjectBookmark | ProjectNote;
export function Resume(props: {
  reviews: ReviewFile[];
  sources: DiscoveredFile[];
  reviewed: Set<string>;
  offline: string[];
  search: string;
  findings: Item[];
  open: (e: SelectedEntry) => void;
  openSource: (f: DiscoveredFile) => void;
  openFinding: (item: Item) => void;
  openSearch: () => void;
  timeline: () => void;
}) {
  const pending = () =>
    props.sources.filter((f) => !props.reviewed.has(sourceKey(f)));
  const next = () => pending().find((f) => !props.offline.includes(f.path));
  const recent = createMemo(() =>
    [...props.findings]
      .sort((a, b) => b.created_at.localeCompare(a.created_at))
      .slice(0, 3),
  );
  return (
    <section
      class="text-xs space-y-2 border-b border-border pb-3"
      aria-label="Resume investigation"
    >
      <h3 class="font-semibold text-txt">Resume investigation</h3>
      <Show when={props.reviews[0]}>
        {(file) => (
          <button
            class="block w-full text-left truncate text-accent"
            title={file().entry.entryPath}
            onClick={() => props.open(file().entry)}
          >
            Last file · {file().entry.name}
          </button>
        )}
      </Show>
      <p>
        {pending().length} of {props.sources.length} sources awaiting review
      </p>
      <Show when={next()}>
        {(file) => (
          <button
            class="text-accent block truncate w-full text-left"
            onClick={() => props.openSource(file())}
          >
            Continue with {file().filename}
          </button>
        )}
      </Show>
      <Show when={props.search}>
        <button
          class="text-accent block truncate w-full text-left"
          title={props.search}
          onClick={props.openSearch}
        >
          Last search · {props.search}
        </button>
      </Show>
      <Show when={recent().length}>
        <h4 class="text-txt-muted">Recent findings</h4>
        <For each={recent()}>
          {(item) => (
            <button
              class="block text-accent w-full text-left truncate"
              onClick={() => props.openFinding(item)}
            >
              {"name" in item ? item.name : item.title}
            </button>
          )}
        </For>
      </Show>
      <button class="text-accent" onClick={props.timeline}>
        Investigation timeline →
      </button>
    </section>
  );
}

/** Legacy view events stored a bare path and the container separately. */
export function timelineEntry(
  event: Pick<ActivityLogEntry, "file_path" | "details">,
  reviews: readonly ReviewFile[],
): SelectedEntry | undefined {
  if (!event.file_path) return;
  const container = event.details?.containerPath;
  const item = event.details?.itemAddr;
  let match: SelectedEntry | undefined;
  for (const { entry } of reviews) {
    if (container != null && entry.containerPath !== container) continue;
    if (item != null && entry.itemAddr !== item) continue;
    const relative = container != null && entry.entryPath === event.file_path;
    if (!relative && entryTarget(entry).target_path !== event.file_path) continue;
    // Older AD1 events can refer to multiple items with exactly the same path.
    if (match) return;
    match = entry;
  }
  return match;
}

export function eventGroup(event: ActivityLogEntry) {
  if (event.action === "evidence_event") return "Evidence events";
  if (event.category === "hash") return "Verification";
  if (event.category === "bookmark" || event.category === "note")
    return "Findings";
  if (event.category === "export" || /report/i.test(event.action))
    return "Reports & exports";
  if (event.category === "file" || event.category === "search")
    return "Examination";
  return "Project";
}
export function Timeline(props: {
  evidenceRequest?: number;
  onRequestHandled?: () => void;
  events: ActivityLogEntry[];
  open: (event: ActivityLogEntry) => void;
  canOpen: (event: ActivityLogEntry) => boolean;
}) {
  const [kind, setKind] = createSignal("All");
  const [query, setQuery] = createSignal("");
  const [limit, setLimit] = createSignal(60);
  const [ascending, setAscending] = createSignal(false);
  createEffect(() => {
    if (!props.evidenceRequest) return;
    setKind("Evidence events");
    setQuery("");
    setLimit(60);
    props.onRequestHandled?.();
  });
  const filtered = createMemo(() => {
    const matches = props.events.filter(
      (e) =>
        (kind() === "All" || kind() === eventGroup(e)) &&
        [e.description, e.file_path, e.action, e.user].some((x) =>
          x?.toLowerCase().includes(query().trim().toLowerCase()),
        ),
    );
    return orderTimeline(matches, { newestFirst: !ascending() }).events;
  });
  const localTime = (e: ActivityLogEntry) => {
    const instant = timelineInstant(e.timestamp);
    return instant ? new Date(instant.second * 1000) : undefined;
  };
  const day = (e: ActivityLogEntry) =>
    localTime(e)?.toLocaleDateString(undefined, {
      dateStyle: "medium",
    }) ?? "Unresolved time";
  return (
    <section
      class="flex flex-col min-h-0 text-xs p-3 gap-2"
      aria-label="Investigation timeline"
    >
      <h3 class="font-semibold">Investigation timeline</h3>
      <input
        class="input w-full"
        type="search"
        aria-label="Filter timeline"
        placeholder="Search events, people or paths"
        value={query()}
        onInput={(e) => setQuery(e.currentTarget.value)}
      />
      <div class="flex gap-2 items-center">
        <select
          class="input flex-1 min-w-0"
          aria-label="Event type"
          onChange={(e) => setKind(e.currentTarget.value)}
        >
          <For
            each={[
              "All",
              "Evidence events",
              "Examination",
              "Verification",
              "Findings",
              "Reports & exports",
              "Project",
            ]}
          >
            {(k) => <option selected={kind() === k}>{k}</option>}
          </For>
        </select>
        <button class="text-accent" onClick={() => setAscending((a) => !a)}>
          {ascending() ? "Oldest first" : "Newest first"}
        </button>
      </div>
      <p class="text-txt-muted">
        {filtered().length} recorded {filtered().length === 1 ? "event" : "events"} · local time
      </p>
      <div class="overflow-auto min-h-0 pr-1">
        <For
          each={filtered().slice(0, limit())}
          fallback={
            <p>
              No matching events. History contains session details and export
              tools.
            </p>
          }
        >
          {(e, i) => (
            <>
              <Show when={!i() || day(filtered()[i() - 1]) !== day(e)}>
                <h4 class="font-semibold pt-3 pb-1">{day(e)}</h4>
              </Show>
              <article class="border-l-2 border-accent/50 pl-2 py-2 space-y-1">
                <p class="text-txt-muted">
                  <span title={e.timestamp}>{localTime(e)?.toLocaleTimeString() ?? e.timestamp}</span> · {eventGroup(e)}{" "}
                  · {e.user}
                </p>
                <p class="break-words">{e.description}</p>
                <Show when={e.file_path}>
                  <p class="text-txt-muted truncate" title={e.file_path}>
                    {e.file_path}
                  </p>
                </Show>
                <Show when={props.canOpen(e)}>
                  <button class="text-accent" onClick={() => props.open(e)}>
                    Open related work
                  </button>
                </Show>
              </article>
            </>
          )}
        </For>
        <Show when={filtered().length > limit()}>
          <button
            class="text-accent p-2"
            onClick={() => setLimit((n) => n + 60)}
          >
            Show more events
          </button>
        </Show>
      </div>
    </section>
  );
}
