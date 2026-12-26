import { createMemo, For, Show } from "solid-js";
import type { DiscoveredFile } from "../../types";
import { sourceKey } from "../../hooks/project/reviewWorkspace";

export function SourceReview(props: {
  files: DiscoveredFile[];
  reviewed: Set<string>;
  offline: string[];
  open: (file: DiscoveredFile) => void;
  change: (file: DiscoveredFile, checked: boolean) => void;
}) {
  const pending = createMemo(() =>
    props.files.filter((f) => !props.reviewed.has(sourceKey(f))),
  );
  const next = () => pending().find((f) => !props.offline.includes(f.path));
  return (
    <Show when={props.files.length}>
      <div class="border-t border-border pt-2 space-y-1">
        <div class="flex flex-wrap justify-between gap-2">
          <h4 class="font-medium">Evidence review</h4>
          <Show when={next()}>
            {(file) => (
              <button class="text-accent" onClick={() => props.open(file())}>
                Open next source
              </button>
            )}
          </Show>
        </div>
        <details>
          <summary class="cursor-pointer">
            {props.files.length - pending().length} of {props.files.length}{" "}
            sources reviewed
          </summary>
          <p class="my-2 text-txt-muted">
            Mark each source when your review is complete. Hash verification is
            tracked separately.
          </p>
          <ul class="max-h-44 overflow-auto space-y-2">
            <For each={props.files}>
              {(file) => (
                <li class="flex gap-2 items-start">
                  <input
                    type="checkbox"
                    aria-label={"Reviewed " + file.filename}
                    checked={props.reviewed.has(sourceKey(file))}
                    onChange={(e) =>
                      props.change(file, e.currentTarget.checked)
                    }
                  />
                  <button
                    class="text-left break-all text-accent disabled:text-txt-muted"
                    title={file.path}
                    disabled={props.offline.includes(file.path)}
                    onClick={() => props.open(file)}
                  >
                    {file.filename}
                    {props.offline.includes(file.path) ? " · unavailable" : ""}
                  </button>
                </li>
              )}
            </For>
          </ul>
        </details>
      </div>
    </Show>
  );
}
