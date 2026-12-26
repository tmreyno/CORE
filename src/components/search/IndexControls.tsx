import type { IndexProgress } from "../../api/search";
import { Show } from "solid-js";
import type { useSearchIndex } from "../../hooks/useSearchIndex";

export type SearchIndexTask = ReturnType<typeof useSearchIndex>;

export function IndexControls(props: {
  index: SearchIndexTask;
  onRetry?: () => void;
}) {
  const task = props.index;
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
            disabled={task.changing()}
            onClick={() =>
              void task.control(task.paused() ? "resume" : "pause")
            }
          >
            {task.paused() ? "Resume indexing" : "Pause indexing"}
          </button>
          <button
            class="btn btn-secondary btn-sm"
            disabled={task.changing()}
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
  if (progress.phase === "scanning") {
    const found = progress.filesIndexed;
    return `Scanning ${name}… ${found > 0 ? found.toLocaleString() + " entries indexed" : ""}`;
  }
  if (progress.currentFile?.startsWith("Container "))
    return `Scanning ${name}…`;
  const action =
    progress.phase === "extractingContent"
      ? "Indexing content"
      : "Indexing names";
  const total = progress.filesTotal
    ? ` of ${progress.filesTotal.toLocaleString()}`
    : "";
  const text = progress.phase === "extractingContent"
    ? ` · ${progress.contentExtracted.toLocaleString()} with text`
    : "";
  return `${action} · ${name} · ${progress.filesIndexed.toLocaleString()}${total} entries${text}`;
}
