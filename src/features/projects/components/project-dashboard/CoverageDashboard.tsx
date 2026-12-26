import { createMemo, createSignal, For, Show } from "solid-js";
import type { DiscoveredFile } from "@/types";
import type { FileHashInfo } from "@/types/hash";
import type { ReviewFile } from "@/features/workspace/components/investigation/Workspace";
import type { SearchIndexTask } from "@/features/search/components/IndexControls";
import { IndexControls, indexingLabel } from "@/features/search/components/IndexControls";
import { coverageLabel } from "@/features/search/components/EvidenceCoverage";
import { Ad1EmbeddedCheck } from "@/features/viewers/components/detail-panel/Ad1EmbeddedCheck";
import { IntegrityWorkspace, type IntegrityActions } from "@/features/integrity/components/IntegrityWorkspace";
import { formatBytes } from "@/utils";
import "./CoverageDashboard.css";

export interface CoverageProps {
  integrity?: IntegrityActions;
  files: DiscoveredFile[];
  index: SearchIndexTask;
  reviews: ReviewFile[];
  hashes: ReadonlyMap<string, FileHashInfo>;
  errors: ReadonlyMap<string, { error?: string }>;
  offline: readonly string[];
  open: (file: DiscoveredFile) => void;
  inspect: (path: string, group: string) => void;
}

export function verificationState(
  hash?: FileHashInfo,
  error?: { error?: string },
  offline = false,
) {
  if (offline) return "Unavailable";
  if (hash?.verified === false) return "Hash mismatch";
  if (error) return "Verification failed";
  if (hash?.fromProjectCache) return "Recheck saved hash";
  if (hash?.comparisonSource === "history") {
    if (!hash.hash || !hash.verifiedAgainst) return "No comparison";
    return hash.hash.toLowerCase() === hash.verifiedAgainst.toLowerCase()
      ? "Prior calculation matches" : "Hash mismatch";
  }
  if (hash?.verified === true) return "Verified";
  return hash?.hash ? "No comparison" : "Verify evidence";
}

export function CoverageDashboard(props: CoverageProps) {
  const review=props.integrity?.review;
  if (!review) return <CoverageContents {...props}/>;
  return <div class="space-y-3">
    <div role="group" aria-label="Evidence view" class="flex flex-wrap gap-1 border-b border-border text-sm">
      <For each={["Search coverage","Evidence integrity"]}>{(label,i) => {
        const selected=()=>review.showing()===(i()===1);
        return <button type="button" aria-pressed={selected()}
          class="px-2.5 py-2 border-b-2 hover:text-accent"
          classList={{"border-accent text-accent":selected(),"border-transparent text-txt-secondary":!selected()}}
          onClick={()=>review.navigate(i()===1)}>
          {label}{i()===1&&review.running()?" · Running":""}
        </button>;
      }}</For>
    </div>
    <Show when={review.showing()} fallback={<CoverageContents {...props}/>}>
      <IntegrityWorkspace {...props} actions={props.integrity!}/>
    </Show>
  </div>;
}

function CoverageContents(props: CoverageProps) {
  const index = props.index;
  const [filter, setFilter] = createSignal("");
  const sources = createMemo(() => {
    const reviewed = new Map<string, number>();
    for (const r of props.reviews)
      if (r.status !== "Pending") {
        const path = r.entry.containerPath;
        reviewed.set(path, (reviewed.get(path) ?? 0) + 1);
      }
    return props.files.map((file) => {
      const path = file.path;
      const hash = props.hashes.get(path);
      const issue = props.errors.get(path);
      const verification = verificationState(
        hash,
        issue,
        props.offline.includes(path),
      );
      const counts = index.stats()?.bySource?.[path];
      const remaining = counts
        ? Math.max(0, counts.files - (reviewed.get(path) ?? 0))
        : null;
      return { file, verification, hash, issue, counts, remaining };
    });
  });
  const visible = () =>
    sources().filter((row) =>
      row.file.path.toLowerCase().includes(filter().trim().toLowerCase()),
    );
  const totals = createMemo(() =>
    sources().reduce(
      (acc, row) => {
        if (row.verification !== "Verified") acc.verify++;
        if (row.counts) {
          acc.files += row.counts.files;
          acc.text += row.counts.searchable;
          acc.unreadable += row.counts.counts.unreadable ?? 0;
          acc.remaining += row.remaining ?? 0;
        }
        return acc;
      },
      { verify: 0, files: 0, text: 0, unreadable: 0, remaining: 0 },
    ),
  );
  const hasIndex = () => sources().some((row) => row.counts);
  const count = (n: number) => (hasIndex() ? n.toLocaleString() : "—");
  const [limit, setLimit] = createSignal(10);
  return (
    <section class="coverage-dashboard space-y-3 text-sm" aria-label="Evidence coverage">
      <div class="coverage-totals grid gap-2">
        <For
          each={
            [
              ["Files with text", () => count(totals().text)],
              ["Awaiting review", () => count(totals().remaining)],
              ["Index read failures", () => count(totals().unreadable)],
              ["Images to verify", () => totals().verify.toLocaleString()],
            ] as const
          }
        >
          {([label, value]) => (
            <div class="border border-border rounded-md bg-bg-secondary p-2.5">
              <span class="text-xs text-txt-secondary">{label}</span>
              <strong class="block text-lg text-txt tabular-nums">
                {value()}
              </strong>
            </div>
          )}
        </For>
      </div>
      <Show
        when={
          index.indexing() ||
          index.opening() ||
          index.indexError() ||
          index.stats()?.checkpointFiles
        }
      >
        <div
          role="status"
          class="flex flex-wrap items-center justify-between gap-2 text-xs rounded-md bg-bg-secondary p-2"
        >
          <span class="break-words">
            {index.indexing()
              ? (index.paused() ? "Paused · " : "") + indexingLabel(index.indexProgress())
              : index.opening()
                ? "Opening index…"
                : index.indexError()}
          </span>
          <Show when={index.stats()?.checkpointFiles && (!index.indexing() || !index.indexProgress()?.resumed)}>
            <span>
              {index.stats()?.checkpointFiles?.toLocaleString()} saved extractions pending validation
            </span>
          </Show>
          <IndexControls index={index} />
        </div>
      </Show>
      <Show
        when={
          !index.opening() &&
          index.indexReady() &&
          !index.indexing() &&
          !index.indexError() &&
          !index.stats()?.contentRequested
        }
      >
        <button
          class="btn btn-sm btn-primary"
          onClick={() => void index.rebuildIndex(true)}
        >
          Index file contents
        </button>
      </Show>
      <p class="text-xs text-txt-muted">
        Counts include file paths and aliases. Text can be partial. Files await
        review until you mark a decision. Index failures count only attempted
        reads. A file with searchable text can still contain damaged blocks.
        <Show when={index.indexing()}>
          {" "}
          Counts reflect the last saved index.
        </Show>
      </p>
      <input
        type="search"
        class="w-full bg-bg-secondary text-txt border border-border rounded-md px-3 py-2"
        aria-label="Find evidence by name or path"
        placeholder="Filter images by name or path"
        value={filter()}
        onInput={(e) => {
          setFilter(e.currentTarget.value);
          setLimit(10);
        }}
      />
      <For
        each={visible().slice(0, limit())}
        fallback={<p>No matching images.</p>}
      >
        {(row) => (
          <article
            class="p-3 space-y-2 rounded-lg border border-border"
            aria-label={row.file.filename}
          >
            <div class="flex items-center justify-between flex-wrap gap-2">
              <button
                class="text-left text-accent hover:underline break-all font-semibold"
                title={row.file.path}
                onClick={() => props.open(row.file)}
              >
                {row.file.filename}
              </button>
              <button
                class="text-xs hover:underline"
                classList={{
                  "text-success": row.verification === "Verified",
                  "text-warning": row.verification !== "Verified",
                }}
                title={row.issue?.error ?? "Open this source in Evidence"}
                onClick={() => props.open(row.file)}
              >
                {row.verification}
                {row.hash && !row.issue && row.verification === "Verified"
                  ? " · " + row.hash.algorithm
                  : ""}
              </button>
            </div>
            <p class="text-xs text-txt-muted truncate" title={row.file.path}>
              {row.file.path}
            </p>
            <Show
              when={row.counts}
              fallback={
                <p class="text-xs">
                  {formatBytes(row.file.size)} ·{" "}
                  {index.indexing() || index.opening()
                    ? "Checking coverage…"
                    : "No indexed entries"}
                </p>
              }
            >
              {(stats) => (
                <>
                  <div class="flex justify-between gap-2 flex-wrap text-xs text-txt-secondary">
                    <span>
                      {stats().searchable.toLocaleString()} of{" "}
                      {stats().files.toLocaleString()} files with text
                    </span>
                    <span>
                      {row.remaining?.toLocaleString()} awaiting review
                    </span>
                  </div>
                  <div
                    aria-hidden="true"
                    class="h-1 bg-bg-secondary rounded overflow-hidden"
                  >
                    <div
                      class="h-full bg-accent"
                      style={{
                        width:
                          (100 * stats().searchable) /
                            Math.max(1, stats().files) +
                          "%",
                      }}
                    />
                  </div>
                  <div class="flex flex-wrap gap-1.5">
                    <For
                      each={Object.entries(stats().counts)
                        .filter(([key, n]) => n && key !== "directory")
                        .sort(
                          ([a], [b]) =>
                            Number(b === "unreadable") -
                            Number(a === "unreadable"),
                        )}
                    >
                      {([key, n]) => (
                        <button
                          class="rounded px-2 py-1 text-xs bg-bg-secondary hover:underline disabled:opacity-60"
                          classList={{
                            "text-warning": [
                              "unreadable",
                              "failed",
                              "ocr_failed",
                              "ocr_unavailable",
                              "encrypted",
                            ].includes(key),
                            "text-accent": ![
                              "unreadable",
                              "failed",
                              "ocr_failed",
                              "ocr_unavailable",
                              "encrypted",
                            ].includes(key),
                          }}
                          title={`Inspect ${row.file.filename} · coverage:${key}`}
                          disabled={index.indexing() || index.opening()}
                          onClick={() => props.inspect(row.file.path, key)}
                        >
                          {coverageLabel(key)} · {n.toLocaleString()}
                        </button>
                      )}
                    </For>
                  </div>
                </>
              )}
            </Show>
            <Show when={props.integrity}>
              <button class="text-xs text-accent hover:underline" onClick={()=>props.integrity?.review.navigate(true,row.file.path)}>
                Review integrity
              </button>
            </Show>
            <Show when={/\.ad1$/i.test(row.file.filename) && !props.offline.includes(row.file.path)}>
              <details class="text-xs">
                <summary class="cursor-pointer text-accent py-1">Check embedded file hashes</summary>
                <Ad1EmbeddedCheck path={row.file.path} busy={index.indexing()} />
              </details>
            </Show>
          </article>
        )}
      </For>
      <Show when={visible().length > limit()}>
        <button class="text-accent" onClick={() => setLimit(limit() + 10)}>
          Show more images
        </button>
      </Show>
    </section>
  );
}
