import type { IndexProgress } from "../../api/search";
import { Show } from "solid-js";
import type { useSearchIndex } from "../../hooks/useSearchIndex";

export type SearchIndexTask = ReturnType<typeof useSearchIndex>;

export function IndexControls(props: {
  index: SearchIndexTask;
  onRetry?: () => void;
}) {
  const task = props.index;
  const busy = () => task.changing() || ["committing", "done"].includes(task.indexProgress()?.phase ?? "");
  return (
    <div class="flex flex-wrap items-center gap-2 text-xs">
      <Show
        when={task.indexing()}
        fallback={
          <Show when={task.indexError()}>
            <button
              class="btn btn-secondary btn-sm"
              disabled={task.opening()}
              onClick={() => {
                void task.retry();
                props.onRetry?.();
              }}
            >
              Retry indexing
            </button>
          </Show>
        }
      >
        <Show
          when={!task.stopping()}
          fallback={<span role="status">Stopping indexing…</span>}
        >
          <button
            class="btn btn-secondary btn-sm"
            disabled={busy()}
            onClick={() =>
              void task.control(task.paused() ? "resume" : "pause")
            }
          >
            {task.paused() ? "Resume indexing" : "Pause indexing"}
          </button>
          <button
            class="btn btn-secondary btn-sm"
            disabled={busy()}
            onClick={() => void task.control("cancel")}
          >
            Stop indexing
          </button>
        </Show>
        <Show when={task.controlError()}>
          <p class="text-warning break-words" role="alert">
            {task.controlError()}
          </p>
        </Show>
      </Show>
    </div>
  );
}

export function indexingLabel(progress: IndexProgress | null) {
  const name = progress?.containerPath?.split(/[\\/]/).pop() || "evidence";
  if (!progress || progress.phase === "done") return "Updating search index…";
  if (progress.phase === "committing") return "Saving search index…";
  if (progress.phase === "scanning") {
    if (progress.currentFile === "Checking existing index") return "Checking saved index…";
    const found = progress.filesIndexed;
    return `Scanning ${name}… ${found > 0 ? found.toLocaleString() + " entries indexed" : ""}`;
  }
  if (progress.currentFile?.startsWith("Container "))
    return `Scanning ${name}…`;
  const action =
    progress.phase === "extractingContent"
      ? "Indexing content"
      : "Indexing names";
  const warning = progress.checkpointError ? " · Cannot save checkpoints" : "";
  if (progress.phase === "extractingContent" && !progress.filesIndexed && !progress.filesTotal) {
    return `${action} · ${name} · Reading first files…${warning}`;
  }
  const total = progress.filesTotal
    ? ` of ${progress.filesTotal.toLocaleString()}`
    : "";
  const text = progress.phase === "extractingContent"
    ? ` · ${progress.contentExtracted.toLocaleString()} with text`
    : "";
  const reuse = progress.resumed ? ` · ${progress.resumed.toLocaleString()} restored` : "";
  return `${action} · ${name} · ${progress.filesIndexed.toLocaleString()}${total} entries${text}${reuse}${warning}`;
}
