import { createMemo, createSignal, For, Show } from "solid-js";
import { useWizard } from "../WizardContext";
import { bookmarkFinding } from "../utils/bookmarkFinding";

export function BookmarkFindings() {
  const ctx = useWizard();
  const [filter, setFilter] = createSignal("");
  const available = createMemo(() => {
    const ids = new Set(ctx.findings().map(item => item.id));
    return (ctx.props.bookmarks ?? []).filter(item => !ids.has(`finding-bm-${item.id}`));
  });
  const matches = createMemo(() => {
    const term = filter().trim().toLowerCase();
    return term ? available().filter(item =>
      [item.name, item.target_path, item.notes, ...(item.tags ?? [])].some(value => value?.toLowerCase().includes(term))
    ) : available();
  });
  return (
    <Show when={ctx.props.bookmarks?.length}>
      <details class="rounded-lg border border-border px-3 py-2 text-xs">
        <summary class="cursor-pointer font-medium text-accent">
          Project bookmarks · {(ctx.props.bookmarks?.length ?? 0) - available().length} of {ctx.props.bookmarks?.length} included
        </summary>
        <Show when={available().length} fallback={<p class="pt-2">All bookmarks are in the findings below.</p>}>
          <p class="py-2 text-txt-secondary">Add a bookmark to this report as an editable finding. Its source path stays attached.</p>
          <input class="input w-full" type="search" placeholder="Filter by name, path, tag or note"
            aria-label="Filter project bookmarks" value={filter()} onInput={e => setFilter(e.currentTarget.value)} />
          <div class="max-h-44 overflow-auto">
            <For each={matches()} fallback={<p class="py-2">No matching bookmarks.</p>}>{item => (
              <div class="flex items-center gap-3 py-2 border-b border-border/50">
                <div class="min-w-0 flex-1">
                  <p class="font-medium truncate">{item.name}</p>
                  <p class="text-txt-muted break-all">{item.target_path}</p>
                </div>
                <button type="button" class="btn btn-secondary btn-sm" aria-label={`Add ${item.name} to findings`}
                  onClick={() => ctx.setFindings(prev => [...prev, bookmarkFinding(item)])}>Add to findings</button>
              </div>
            )}</For>
          </div>
        </Show>
      </details>
    </Show>
  );
}
