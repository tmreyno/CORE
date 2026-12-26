import { Index, Show } from "solid-js";
import type { ProgressItem } from "@/features/workspace/components/StatusBar";
import { IndexControls, type SearchIndexTask } from "@/features/search/components/IndexControls";

export function RunningJobs(props: {
  jobs: ProgressItem[];
  index: SearchIndexTask;
}) {
  return (
    <div class="p-3 text-xs flex-1 min-h-0 overflow-auto space-y-3">
      <Show when={props.index.indexError()}>
        <div class="space-y-2">
          <p class="text-warning break-words">{props.index.indexError()}</p>
          <IndexControls index={props.index} />
        </div>
      </Show>
      <Index
        each={props.jobs}
        fallback={<p class="text-txt-muted">No running jobs</p>}
      >
        {(job) => (
          <Show when={job().id} keyed>
            {(_id) => (
              <section class="border border-border rounded-lg p-2 space-y-2">
                <div class="font-medium break-words">{job().label}</div>
                <Show when={!job().indeterminate}>
                  <div class="flex items-center gap-2">
                    <progress
                      aria-label={job().label}
                      class="min-w-0 flex-1 h-1.5 accent-accent"
                      max="100"
                      value={job().progress}
                    />
                    <span>{Math.round(job().progress)}%</span>
                  </div>
                </Show>
                <Show
                  when={job().id === "search-index"}
                  fallback={
                    <div class="flex gap-2 flex-wrap">
                      <Show when={job().onClick}>
                        <button
                          class="btn btn-secondary btn-sm"
                          onClick={() => job().onClick?.()}
                        >
                          View details
                        </button>
                      </Show>
                      <Show when={job().onCancel}>
                        <button
                          class="btn btn-secondary btn-sm"
                          onClick={() => job().onCancel?.()}
                        >
                          {job().cancelTitle ?? "Cancel"}
                        </button>
                        <Show when={job().onStopPending}>
                          <button
                            class="btn btn-secondary btn-sm"
                            onClick={() => job().onStopPending?.()}
                          >
                            Cancel waiting files
                          </button>
                        </Show>
                        <Show when={job().isPausable}>
                          <p class="text-txt-muted">
                            Active files finish when you pause or cancel waiting
                            files.
                          </p>
                        </Show>
                      </Show>
                      <Show when={job().controlError}>
                        <p class="text-warning" role="alert">
                          {job().controlError}
                        </p>
                      </Show>
                    </div>
                  }
                >
                  <Show when={!props.index.stopping()}>
                    <IndexControls index={props.index} />
                  </Show>
                  <p class="text-txt-muted">
                    Pause takes effect between entries. If you stop, check
                    coverage before relying on results.
                  </p>
                </Show>
              </section>
            )}
          </Show>
        )}
      </Index>
    </div>
  );
}
