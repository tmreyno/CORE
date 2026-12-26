import { batch, createMemo, createSignal, For, Show } from "solid-js";
import type { ProjectBookmark, ProjectNote } from "@/types/project";
import type { Finding } from "@/features/reporting/components/report/types";
import { bookmarkFinding } from "@/features/reporting/components/report/wizard/utils/bookmarkFinding";

type Item = ProjectBookmark | ProjectNote;
const key = (item: Item) => ("name" in item ? "bm-" : "note-") + item.id;
const title = (item: Item) => ("name" in item ? item.name : item.title);
const body = (item: Item) => ("name" in item ? item.notes : item.content);
const query = (item: Item) =>
  "name" in item && typeof item.context?.searchQuery === "string"
    ? item.context.searchQuery
    : "";
export function asFinding(item: Item): Finding {
  if ("name" in item) return bookmarkFinding(item);
  return {
    id: "finding-" + key(item),
    title: item.title,
    description: item.content,
    category: item.tags?.find((t) => t !== "Reviewed") || "Note",
    severity:
      item.priority === "critical"
        ? "Critical"
        : item.priority === "high"
          ? "High"
          : "Informational",
    artifact_paths: item.target_path ? [item.target_path] : [],
    timestamps: [item.created_at],
    evidence_refs: [],
    analysis: "",
  };
}

export function Findings(props: {
  filter?: string;
  pending?: boolean;
  onFilter?: (filter:string,pending:boolean)=>void;
  bookmarks: ProjectBookmark[];
  notes: ProjectNote[];
  open: (item: Item) => void;
  update: (item: Item, tags: string[]) => void;
  report?: (findings: Finding[]) => void;
}) {
  const [filter, setFilter] = createSignal(props.filter ?? "");
  const [tag, setTag] = createSignal("");
  const [selected, setSelected] = createSignal(new Set<string>());
  const [pending, setPending] = createSignal(props.pending ?? false);
  const items = createMemo(() =>
    [...props.bookmarks, ...props.notes].sort((a, b) =>
      b.created_at.localeCompare(a.created_at),
    ),
  );
  const reviewed = (item: Item) => item.tags?.includes("Reviewed");
  const remaining = createMemo(() => items().filter((i) => !reviewed(i)));
  const visible = createMemo(() => {
    const term = filter().trim().toLowerCase();
    return (pending() ? remaining() : items()).filter(
      (i) =>
        !term ||
        [title(i), body(i), i.target_path, query(i), ...(i.tags ?? [])].some(
          (s) => s?.toLowerCase().includes(term),
        ),
    );
  });
  const checked = createMemo(() =>
    visible().filter((i) => selected().has(key(i))),
  );
  const clear = () => setSelected(new Set<string>());
  function apply(value: string, remove = false) {
    if (!value) return;
    batch(() => {
      for (const item of checked()) {
        const tags = item.tags ?? [];
        if (tags.includes(value) === remove)
          props.update(
            item,
            remove ? tags.filter((t) => t !== value) : [...tags, value],
          );
      }
      setTag("");
      clear();
    });
  }
  const [limit, setLimit] = createSignal(50);
  const reset = () => {
    clear();
    setLimit(50);
    props.onFilter?.(filter(),pending());
  };
  return (
    <section aria-label="All findings" class="flex flex-col min-h-0 text-xs">
      <div class="p-3 space-y-2 border-b border-border">
        <div class="flex flex-wrap justify-between gap-2">
          <span>
            {items().length - remaining().length} of {items().length} reviewed
          </span>
          <label>
            <input
              type="checkbox"
              checked={pending()}
              onChange={(e) => {
                setPending(e.currentTarget.checked);
                reset();
              }}
            />{" "}
            Needs review
          </label>
        </div>
        <input
          type="search"
          class="input w-full"
          aria-label="Filter findings"
          placeholder="Search findings, paths, tags or queries"
          value={filter()}
          onInput={(e) => {
            setFilter(e.currentTarget.value);
            reset();
          }}
        />
        <Show when={visible().length}>
          <div class="flex flex-wrap gap-2 items-center">
            <button
              class="text-accent"
              onClick={() =>
                checked().length === visible().length
                  ? clear()
                  : setSelected(new Set(visible().map(key)))
              }
            >
              {checked().length === visible().length
                ? "Clear selection"
                : "Select all " + visible().length}
            </button>
            <span>{checked().length} selected</span>
          </div>
        </Show>
        <Show when={checked().length}>
          <form
            class="flex gap-1"
            onSubmit={(e) => {
              e.preventDefault();
              apply(tag().trim());
            }}
          >
            <input
              class="input flex-1 min-w-0"
              aria-label="Finding tag"
              placeholder="Tag selected items"
              value={tag()}
              onInput={(e) => setTag(e.currentTarget.value)}
            />
            <button class="btn btn-secondary btn-sm" disabled={!tag().trim()}>
              Add tag
            </button>
          </form>
          <div class="flex flex-wrap gap-2">
            <button class="text-accent" onClick={() => apply("Reviewed")}>
              Mark reviewed
            </button>
            <button class="text-accent" onClick={() => apply("Reviewed", true)}>
              Mark unreviewed
            </button>
            <Show when={props.report}>
              <button
                class="btn btn-primary btn-sm"
                onClick={() => props.report?.(checked().map(asFinding))}
              >
                New report with {checked().length} selected
              </button>
            </Show>
          </div>
        </Show>
      </div>
      <div class="overflow-auto min-h-0">
        <For
          each={visible().slice(0, limit())}
          fallback={
            <p class="p-3 text-txt-muted">
              {items().length
                ? "No matching findings."
                : "Bookmark a file or create a note to start reviewing findings."}
            </p>
          }
        >
          {(item) => (
            <article class="p-3 space-y-1 border-b border-border break-words">
              <label class="flex gap-2 items-start font-medium">
                <input
                  type="checkbox"
                  checked={selected().has(key(item))}
                  onChange={(e) => {
                    const next = new Set(selected());
                    if (e.currentTarget.checked) next.add(key(item));
                    else next.delete(key(item));
                    setSelected(next);
                  }}
                />
                {title(item)}
              </label>
              <p class="text-txt-muted">
                {"name" in item ? "Bookmark" : "Note"} ·{" "}
                {item.created_at.slice(0, 10)}{" "}
                {item.tags?.map((t) => " · " + t)}
              </p>
              <Show when={query(item)}>
                <p>Search “{query(item)}”</p>
              </Show>
              <Show when={body(item)}>
                <details>
                  <summary class="cursor-pointer truncate">
                    {body(item)}
                  </summary>
                  <p class="whitespace-pre-wrap select-text">{body(item)}</p>
                </details>
              </Show>
              <Show when={item.target_path}>
                <button
                  class="text-left text-accent hover:underline break-all"
                  onClick={() => props.open(item)}
                >
                  Open source · {item.target_path}
                </button>
              </Show>
            </article>
          )}
        </For>
        <Show when={visible().length > limit()}>
          <button
            class="p-3 text-accent"
            onClick={() => setLimit((n) => n + 50)}
          >
            Show more findings
          </button>
        </Show>
      </div>
    </section>
  );
}
