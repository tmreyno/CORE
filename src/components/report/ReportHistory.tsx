import { createMemo, createSignal, For, onMount, Show } from "solid-js";
import { isTauri } from "../../utils/platform";
import { invoke } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import type { DbReportRecord } from "../../types/projectDb";
import type { ProjectReportRecord } from "../../types/project";
import { readRevision, type Revision } from "./wizard/revision";

export function ReportHistory(props: {
  records: ProjectReportRecord[];
  issued?: ProjectReportRecord;
  onClose: () => void;
  onProject: () => void;
  onFindings: () => void;
  onNew: (data?: Revision) => void;
}) {
  const [history, setHistory] = createSignal<DbReportRecord[]>([]);
  const [error, setError] = createSignal("");
  const [loading, setLoading] = createSignal(true);
  async function run(action: () => Promise<void>) {
    setError("");
    try {
      await action();
    } catch (err) {
      setError(String(err));
    }
  }
  onMount(() =>
    run(async () => {
      try {
        if (isTauri)
          setHistory(
            (await invoke<DbReportRecord[]>("project_db_get_reports")) ?? [],
          );
      } finally {
        setLoading(false);
      }
    }),
  );
  const largeDrafts = createMemo(() => {
    const drafts = new Map<string, Record<string, unknown>>();
    for (const item of [...props.records, props.issued]) {
      if (item?.config?.projectOnly && Array.isArray(item.config.chunks))
        drafts.set(item.id, item.config);
    }
    return drafts;
  });
  const rows = createMemo(() => {
    const all = new Map(history().map((row) => [row.id, row]));
    for (const item of [...props.records, props.issued]) {
      if (!item) continue;
      const existing = all.get(item.id);
      if (existing && (item !== props.issued || existing.status !== "completed")) continue;
      all.set(item.id, {
        ...item,
        reportType: item.report_type,
        generatedAt: item.generated_at,
        generatedBy: item.generated_by,
        outputPath: item.output_path,
        config: item.config?.projectOnly
          ? undefined
          : JSON.stringify(item.config),
      });
    }
    return [...all.values()].sort((a, b) =>
      b.generatedAt.localeCompare(a.generatedAt),
    );
  });
  return (
    <section
      class="absolute inset-0 z-20 bg-bg-panel p-5 overflow-auto text-sm"
      aria-label="Reports"
    >
      <div class="flex flex-wrap gap-2 items-center">
        <h2 class="text-lg font-semibold mr-auto">Reports</h2>
        <button class="btn btn-primary" onClick={() => props.onNew()}>
          New report
        </button>
        <button class="btn btn-secondary" onClick={props.onClose}>
          Return to review
        </button>
      </div>
      <div class="flex gap-3 my-3 text-accent">
        <button onClick={props.onProject}>Project</button>
        <button onClick={props.onFindings}>Findings</button>
      </div>
      <Show when={error()}>
        <p role="alert" class="text-warning break-all">
          {error()}
        </p>
      </Show>
      <Show when={!isTauri}>
        <p class="text-txt-muted">
          Open the desktop app for database history and local report files.
        </p>
      </Show>
      <Show when={loading()}>Loading report history…</Show>
      <Show when={!loading() && !rows().length && !error()}>
        No reports yet. Choose Forensic Examination to include findings.
      </Show>
      <For each={rows()}>
        {(row) => {
          // Defer parsing large snapshots until the examiner requests one.
          const data = () =>
            largeDrafts().get(row.id) || readRevision(row.config);
          return (
            <article class="border-t border-border py-4 space-y-2">
              <h3 class="font-semibold">
                {row.title} · {row.format.toUpperCase()}
              </h3>
              <p>
                {row.status === "completed" && row.id === props.issued?.id ? "Report saved" : row.status} ·{" "}
                {new Date(row.generatedAt).toLocaleString()} · {row.generatedBy}
              </p>
              <Show when={largeDrafts().has(row.id)}>
                <p class="text-xs text-txt-muted">
                  This large revision is stored with the project. Save the project before closing to keep it editable.
                </p>
              </Show>
              <Show when={row.error}>
                <p class="text-warning break-all select-text">{row.error}</p>
              </Show>
              <Show when={row.status !== "completed" && row.outputPath}>
                <p class="text-xs text-txt-muted break-all select-text">
                  Intended destination · {row.outputPath}
                </p>
              </Show>
              <Show when={row.status === "completed" && row.outputPath}>
                {(path) => (
                  <>
                    <p class="text-xs text-txt-muted break-all select-text">
                      {path()}
                    </p>
                    <div class="flex gap-2 flex-wrap">
                      <button
                        disabled={!isTauri}
                        class="btn btn-secondary btn-sm"
                        onClick={() =>
                          run(() =>
                            invoke("open_report_document", { path: path() }),
                          )
                        }
                      >
                        Open
                      </button>
                      <button
                        disabled={!isTauri}
                        class="btn btn-secondary btn-sm"
                        onClick={() => run(() => revealItemInDir(path()))}
                      >
                        Reveal in folder
                      </button>
                      <Show
                        when={data()}
                        fallback={
                          <span class="text-xs">No revision data saved</span>
                        }
                      >
                        <button
                          class="btn btn-secondary btn-sm"
                          onClick={() => {
                            const config = largeDrafts().get(row.id);
                            const revision = readRevision(config ?? row.config);
                            if (revision) props.onNew(revision);
                            else
                              setError(
                                "The saved revision is incomplete. Open the original report to review it.",
                              );
                          }}
                        >
                          Revise or generate another format
                        </button>
                      </Show>
                    </div>
                  </>
                )}
              </Show>
            </article>
          );
        }}
      </For>
    </section>
  );
}
