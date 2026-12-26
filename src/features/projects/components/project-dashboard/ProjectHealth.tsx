import { For, Show } from "solid-js";
import type { useEvidenceAvailability } from "@/features/evidence/hooks/useEvidenceAvailability";
import { indexingLabel, type SearchIndexTask } from "@/features/search/components/IndexControls";
import { coverageDescription } from "@/features/search/components/EvidenceCoverage";

export function ProjectHealth(props: {
  review?: import("solid-js").JSX.Element;
  index: SearchIndexTask;
  availability: ReturnType<typeof useEvidenceAvailability>;
  files: number;
  running: number;
  errors: number;
  scanning: boolean;
  desktop: boolean;
  onJobs: (view: "Running" | "Errors") => void;
  onRescan: () => void;
  onAdd: () => void;
}) {
  const index = props.index;
  const paths = props.availability;
  const stats = () => index.stats();
  return (
    <section
      class="rounded-lg border border-border p-2.5 space-y-2 text-xs"
      aria-label="Project health"
    >
      <h3 class="font-semibold text-txt">Project health</h3>
      <div class="flex items-center gap-3 flex-wrap">
        <button
          class="text-accent hover:underline"
          onClick={() => props.onJobs("Running")}
        >
          {props.running} active {props.running === 1 ? "job" : "jobs"}
        </button>
        <button
          class="hover:underline"
          classList={{
            "text-warning": props.errors > 0,
            "text-accent": !props.errors,
          }}
          onClick={() => props.onJobs("Errors")}
        >
          {props.errors} job {props.errors === 1 ? "issue" : "issues"}
        </button>
      </div>
      {props.review}
      <Show when={props.desktop && props.files > 0}>
        <div class="border-t border-border pt-2 space-y-1">
          <div class="flex justify-between gap-2 flex-wrap">
            <span>Evidence paths</span>
            <button
              class="text-accent hover:underline"
              disabled={paths.checking() || props.scanning}
              onClick={() => void paths.check()}
            >
              {paths.checking() ? "Checking…" : "Check again"}
            </button>
          </div>
          <Show when={paths.error()}>
            <p class="text-warning">{paths.error()}</p>
          </Show>
          <Show
            when={
              !paths.checking() && !paths.error() && !paths.offline().length
            }
          >
            <p class="text-txt-muted">
              {props.files} of {props.files} primary paths found
            </p>
          </Show>
          <Show when={paths.offline().length}>
            <p class="text-warning">
              {paths.offline().length} unavailable. Reconnect the drive or
              restore the original paths, then check again.
            </p>
            <ul class="max-h-24 overflow-auto break-all select-text">
              <For each={paths.offline()}>{(path) => <li>{path}</li>}</For>
            </ul>
            <button class="text-accent hover:underline" onClick={props.onAdd}>
              Add a moved image as a new source…
            </button>
          </Show>
          <button
            class="text-accent hover:underline"
            disabled={
              props.scanning || paths.checking() || !!paths.offline().length
            }
            onClick={props.onRescan}
          >
            Rescan evidence folder
          </button>
        </div>
      </Show>
      <Show when={props.desktop}>
        <div class="border-t border-border pt-2 space-y-1">
          <h4 class="font-medium">Search coverage</h4>
          <Show when={index.indexing()}>
            <button
              class="text-accent text-left break-all"
              onClick={() => props.onJobs("Running")}
            >
              {index.stopping()
                ? "Stopping indexing…"
                : index.paused()
                  ? "Indexing paused"
                  : indexingLabel(index.indexProgress())}
            </button>
          </Show>
          <Show when={index.indexError()}>
            <button
              class="text-warning text-left max-h-24 overflow-auto break-words"
              onClick={() => props.onJobs("Errors")}
            >
              {index.indexError()}
            </button>
          </Show>
          <Show
            when={!index.indexing() && stats()}
            fallback={index.opening() ? "Opening index…" : undefined}
          >
            {(s) => (
              <p class="text-txt-muted">
                {s().coverage
                  ? coverageDescription(s().coverage!)
                  : `${s().numDocs.toLocaleString()} indexed entries`}
                <Show when={s().contentIndexedDocs}>
                  {" "}
                  · {s().contentIndexedDocs.toLocaleString()} with indexed text
                </Show>
              </p>
            )}
          </Show>
          <Show
            when={
              !index.indexReady() && !index.opening() && !index.indexError()
            }
          >
            <p class="text-txt-muted">Save the project to enable indexing.</p>
          </Show>
        </div>
      </Show>
    </section>
  );
}
