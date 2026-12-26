import { createEffect, createMemo, createSignal, For, on, onCleanup, Show } from "solid-js";
import { logicalInfoFast } from "@/api/native";
import type { ContainerInfo, DiscoveredFile } from "@/types";
import type { HashAlgorithmName } from "@/types/hash";
import type { CoverageProps } from "@/features/projects/components/project-dashboard/CoverageDashboard";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree/types";
import { formatBytes } from "@/utils";
import { AcquisitionCheck, acquisitionLabel } from "./AcquisitionCheck";
import { Ad1EmbeddedCheck, describeFailure } from "@/features/viewers/components/detail-panel/Ad1EmbeddedCheck";
import {
  errorText,
  inventoryChanged,
  partIssue,
  sourceRoles,
  supportsParts,
  type EmbeddedFailure,
  type IntegrityReview,
  type SourceRole,
} from "../integrity";
import "./integrity.css";

export interface IntegrityActions {
  review: IntegrityReview;
  algorithm: () => HashAlgorithmName;
  progress: (path: string) => number | undefined;
  checkPaths: () => Promise<void>;
  compute: (
    file: DiscoveredFile,
    algorithm: HashAlgorithmName,
    beforePublish: () => Promise<void>,
  ) => Promise<string | undefined>;
  openEntry: (entry: SelectedEntry) => void;
  bookmark: (entry: SelectedEntry, note: string, checkedAt: string) => void;
}

type Props = CoverageProps & { actions: IntegrityActions };
type Row = ReturnType<IntegrityReview["get"]>;
const hasIssue = (s: Row) => !!s.scanError || (!!s.inventory && partIssue(s.inventory));
const badFiles = (s: Row) =>
  !!(
    s.check?.error ||
    s.check?.result?.unreadable ||
    s.check?.result?.mismatched ||
    s.check?.result?.noDigest
  );
const partLabel = (s: Row) => {
  const v = s.inventory;
  if (!supportsParts(s.path)) return "Not supported";
  if (s.scanning) return "Checking…";
  if (s.scanError) return "Check failed";
  if (!v) return "Unchecked";
  const counts = v.available.toLocaleString() + " / " + (v.expected?.toLocaleString() ?? "?");
  return partIssue(v) ? counts + " · Review" : counts + " present";
};
function embeddedLabel(s: Row) {
  if (!/\.ad1$/i.test(s.path)) return "AD1 only";
  if (s.verifying) return "Checking…";
  if (s.check?.error) return "Incomplete";
  const r = s.check?.result;
  if (!r) return "Unchecked";
  const prefix = inventoryChanged(s) ? "Changed · " : s.historical ? "Previous · " : "";
  return (
    prefix +
    (r.unreadable
      ? r.unreadable + " unreadable"
      : r.mismatched
        ? r.mismatched + " mismatched"
        : r.noDigest
          ? r.noDigest + " without digest"
          : r.matched + " matched")
  );
}

export function IntegrityWorkspace(props: Props) {
  const review = props.actions.review;
  const file = () => props.files.find((f) => f.path === review.selected());
  const [query, setQuery] = createSignal("");
  const [issues, setIssues] = createSignal(false);
  const [limit, setLimit] = createSignal(25);
  const unreadable = (path: string) => props.index.stats()?.bySource?.[path]?.counts.unreadable ?? 0;
  const offline = (f: DiscoveredFile) => props.offline.includes(f.path);
  const warning = (f: DiscoveredFile) => {
    const s = review.get(f.path);
    return (
      hasIssue(s) ||
      offline(f) ||
      badFiles(s) ||
      inventoryChanged(s) ||
      s.changedSinceScan ||
      !!s.hashError ||
      props.hashes.get(f.path)?.verified === false ||
      props.errors.has(f.path) ||
      unreadable(f.path) > 0
    );
  };
  const problems = createMemo(() => props.files.filter(warning).length);
  const visible = createMemo(() =>
    props.files.filter(
      (f) => (!issues() || warning(f)) && f.path.toLowerCase().includes(query().trim().toLowerCase()),
    ),
  );
  const busyName = () => props.files.find((f) => f.path === review.running())?.filename;
  // Header checks are cheap. Opening the workspace never starts a full read.
  createEffect(
    on(
      () => props.files,
      () => void review.refresh(),
    ),
  );
  return (
    <section class="integrity-review space-y-3 min-w-0" aria-label="Evidence integrity">
      <div class="flex items-center justify-between gap-2 flex-wrap">
        <h3 class="font-semibold text-txt">Evidence integrity</h3>
        <button
          class="btn btn-secondary btn-sm"
          disabled={review.refreshing() || !!review.running()}
          onClick={() => {
            void props.actions.checkPaths();
            void review.refresh();
          }}
        >
          {review.refreshing() ? "Checking parts…" : "Refresh segments"}
        </button>
      </div>
      <Show when={!review.running() && review.blocked()}>
        <p role="status" class="text-xs text-txt-secondary">
          Verification will be available when the current scan, indexing or hash job finishes.
        </p>
      </Show>
      <Show when={busyName()}>
        {(name) => (
          <button
            class="block text-accent text-left break-all hover:underline text-xs"
            onClick={() => review.navigate(true, review.running())}
          >
            {review.get(review.running()!).verifying ? "Checking embedded files" : "Hashing image"} · {name()}
          </button>
        )}
      </Show>
      <Show
        when={file()}
        keyed
        fallback={
          <>
            <p class="text-xs text-txt-secondary">
              Segment checks inspect part names and headers. Hash checks read the data. Select an image to
              verify it or inspect an issue.
            </p>
            <div class="flex flex-wrap gap-2 items-center text-xs">
              <input
                type="search"
                class="min-w-0 flex-1 rounded-md border border-border bg-bg-secondary p-2"
                aria-label="Find image for integrity review"
                placeholder="Filter images"
                value={query()}
                onInput={(e) => {
                  setQuery(e.currentTarget.value);
                  setLimit(25);
                }}
              />
              <button
                class="btn-sm"
                aria-pressed={issues()}
                classList={{ "text-warning": issues() }}
                onClick={() => setIssues(!issues())}
              >
                {issues() ? "Show all images" : "Needs attention · " + problems()}
              </button>
            </div>
            <div class="rounded-lg border border-border overflow-hidden divide-y divide-border">
              <For
                each={visible().slice(0, limit())}
                fallback={
                  <p class="p-3 text-xs">
                    {issues() && !query()
                      ? "No flagged issues. Unchecked images still require verification."
                      : "No matching images."}
                  </p>
                }
              >
                {(f) => {
                  const s = () => review.get(f.path);
                  const hash = () => props.hashes.get(f.path);
                  const hashError = () => s().hashError || props.errors.get(f.path)?.error;
                  const stats = () => props.index.stats()?.bySource?.[f.path];
                  return (
                    <button
                      aria-label={"Review integrity of " + f.filename}
                      title={f.path}
                      class="block w-full text-left p-3 space-y-2 hover:bg-bg-hover focus-visible:bg-bg-hover"
                      onClick={() => review.navigate(true, f.path)}
                    >
                      <span class="flex flex-wrap gap-x-2 items-baseline">
                        <span class="font-semibold text-accent break-all">{f.filename}</span>
                        <Show when={s().role}>
                          <span class="text-xs text-txt-secondary">{s().role}</span>
                        </Show>
                        <Show when={warning(f)}>
                          <span class="ml-auto text-xs text-warning">Needs attention</span>
                        </Show>
                      </span>
                      <span class="integrity-values text-xs">
                        <span>
                          <span>Segments</span>
                          <strong classList={{ "text-warning": hasIssue(s()) || offline(f) }}>
                            {offline(f) ? "Primary unavailable" : partLabel(s())}
                          </strong>
                        </span>
                        <span>
                          <span>Image hash</span>
                          <strong classList={{ "text-warning": !!hashError() || hash()?.verified === false }}>
                            {s().hashing
                              ? "Hashing…"
                              : acquisitionLabel(f, hash(), hashError(), hasIssue(s()) || offline(f))}
                          </strong>
                        </span>
                        <span>
                          <span>Embedded files</span>
                          <strong classList={{ "text-warning": badFiles(s()) }}>{embeddedLabel(s())}</strong>
                        </span>
                        <span>
                          <span>Index read failures</span>
                          <strong classList={{ "text-warning": unreadable(f.path) > 0 }}>
                            {stats() && props.index.stats()?.contentRequested
                              ? unreadable(f.path).toLocaleString()
                              : "—"}
                          </strong>
                        </span>
                      </span>
                    </button>
                  );
                }}
              </For>
            </div>
            <Show when={visible().length > limit()}>
              <button class="text-accent" onClick={() => setLimit((n) => n + 25)}>
                Show more images
              </button>
            </Show>
            <p class="text-xs text-txt-muted">
              Counts refer to individual paths. A search can find text in a file that fails whole-file
              verification.
            </p>
          </>
        }
      >
        {(f) => <SourceDetail {...props} file={f} />}
      </Show>
    </section>
  );
}

function SourceDetail(props: Props & { file: DiscoveredFile }) {
  const file = props.file;
  const path = file.path;
  const { review } = props.actions;
  const s = () => review.get(path);
  const stats = () => props.index.stats()?.bySource?.[path];
  const failed = () => stats()?.counts.unreadable ?? 0;
  const offline = () => props.offline.includes(path);
  const unavailable = () => hasIssue(s()) || offline() || (supportsParts(path) && !s().inventory);
  const [info, setInfo] = createSignal<ContainerInfo>();
  const [loading, setLoading] = createSignal(false);
  const [error, setError] = createSignal("");
  createEffect(
    on([() => s().checkedAt, offline], () => {
      let active = true;
      onCleanup(() => {
        active = false;
      });
      setError("");
      setLoading(false);
      if (unavailable()) {
        setInfo(undefined);
        return;
      }
      setLoading(true);
      void logicalInfoFast<ContainerInfo>({ inputPath: path })
        .then((value) => {
          if (active) setInfo(value);
        })
        .catch((e) => {
          if (active) {
            setInfo(undefined);
            setError(errorText(e));
          }
        })
        .finally(() => {
          if (active) setLoading(false);
        });
    }),
  );
  const entry = (f: EmbeddedFailure): SelectedEntry => ({
    name: f.path.split(/[\\/]/).pop() || f.path,
    entryPath: f.path,
    containerType: file.container_type,
    containerPath: path,
    isDir: false,
    itemAddr: f.itemAddr,
    dataAddr: f.dataAddr || null,
    size: f.size,
  });
  const progress = () => props.actions.progress(path);
  return (
    <div class="space-y-3">
      <div class="flex flex-wrap items-center gap-2">
        <button class="text-xs text-accent hover:underline" onClick={() => review.navigate(true)}>
          ← All images
        </button>
        <select
          aria-label="Image under review"
          class="flex-1 min-w-0 rounded bg-bg-secondary border border-border text-xs p-1.5"
          onChange={(e) => review.navigate(true, e.currentTarget.value)}
        >
          <For each={props.files}>
            {(source) => (
              <option value={source.path} selected={source.path === path}>
                {source.filename}
              </option>
            )}
          </For>
        </select>
      </div>
      <div class="space-y-2">
        <div class="flex flex-wrap items-center justify-between gap-1">
          <h4 class="font-semibold break-all">{file.filename}</h4>
          <button
            class="text-xs text-accent hover:underline disabled:opacity-50"
            disabled={offline()}
            onClick={() => props.open(file)}
          >
            Browse image
          </button>
        </div>
        <p class="text-xs text-txt-muted break-all select-text">{path}</p>
        <label class="flex flex-wrap gap-2 items-center text-xs">
          Evidence role
          <select
            class="rounded bg-bg-secondary p-1 border border-border"
            value={s().role ?? "Unspecified"}
            onChange={(e) => review.designate(path, e.currentTarget.value as SourceRole)}
          >
            <For each={sourceRoles}>{(role) => <option>{role}</option>}</For>
          </select>
        </label>
        <Show
          when={s().role === "Reconstruction"}
          fallback={<p class="text-xs text-txt-muted">The examiner assigns this label for the project.</p>}
        >
          <p class="text-xs text-warning">
            Results apply to this reconstruction only. Verify original images separately.
          </p>
        </Show>
      </div>
      <Parts state={s()} file={file} />
      <Show when={offline()}>
        <p class="text-warning text-xs">
          Primary path unavailable. Reconnect the image and refresh segments.
        </p>
      </Show>
      <Show when={/\.ad1$/i.test(path)}>
        <Ad1EmbeddedCheck
          path={path}
          busy={unavailable() || !!s().scanning}
          unavailable={offline()}
          initialFilter={review.failureQuery()}
          open={(row) => {
            props.actions.openEntry(entry(row));
          }}
          bookmark={(row) => {
            const time = s().check!.at;
            const note = [file.filename, s().role, "Embedded check " + time, describeFailure(row)]
              .filter(Boolean)
              .join(" · ");
            props.actions.bookmark(entry(row), note, time);
          }}
        />
      </Show>
      <div class="rounded-lg border border-border p-3 space-y-2">
        <Show when={loading()}>
          <p class="text-xs text-txt-muted">Reading references…</p>
        </Show>
        <Show when={error()}>
          <p class="text-warning text-xs break-all">Reference information unavailable. {error()}</p>
        </Show>
        <AcquisitionCheck
          file={file}
          hash={props.hashes.get(path)}
          info={info()}
          error={s().hashError || props.errors.get(path)?.error}
          algorithm={props.actions.algorithm()}
          busy={loading() || unavailable() || review.blocked() || !!review.running() || !!s().scanning}
          stale={unavailable() || !!error() || loading()}
          onVerify={(algorithm) =>
            void review.verifyHash(path, (guard) => props.actions.compute(file, algorithm, guard))
          }
        />
        <Show when={progress() != null}>
          <progress class="w-full h-2" aria-label="Image hashing progress" max="100" value={progress()} />
        </Show>
      </div>
      <section class="rounded-lg border border-border p-3 text-xs space-y-2">
        <h4 class="font-semibold text-sm">Search index</h4>
        <Show
          when={stats() && props.index.stats()?.contentRequested}
          fallback={<p>No saved content index for this image.</p>}
        >
          <p>
            {stats()?.searchable.toLocaleString()} of {stats()?.files.toLocaleString()} files with text ·{" "}
            {failed().toLocaleString()} read failures
          </p>
          <Show when={failed()}>
            <button
              class="text-accent hover:underline"
              disabled={props.index.indexing() || props.index.opening()}
              onClick={() => props.inspect(path, "unreadable")}
            >
              Inspect index failures
            </button>
          </Show>
          <p class="text-txt-muted">
            The index reads selected content. Whole-file checks can expose damage outside those ranges.
          </p>
        </Show>
      </section>
    </div>
  );
}

function Parts(props: { state: Row; file: DiscoveredFile }) {
  const [issues, setIssues] = createSignal(false);
  const [limit, setLimit] = createSignal(50);
  const parts = () => props.state.inventory?.parts ?? [];
  const shown = createMemo(() => parts().filter((p) => !issues() || p.issue));
  return (
    <section class="rounded-lg border border-border p-3 space-y-2 text-xs" aria-label="Segment inspection">
      <div class="flex items-baseline justify-between flex-wrap gap-2">
        <h4 class="text-sm font-semibold">Segments</h4>
        <span role="status" classList={{ "text-warning": hasIssue(props.state) }}>
          {partLabel(props.state)}
        </span>
      </div>
      <Show when={props.state.scanError}>
        <p class="text-warning break-all">{props.state.scanError}</p>
      </Show>
      <Show when={props.state.inventory}>
        {(v) => (
          <>
            <For each={v().issues}>{(issue) => <p class="text-warning break-words">{issue}</p>}</For>
            <Show when={partIssue(v())}>
              <p class="text-warning">
                Restore the affected parts, then refresh segments before verification.
              </p>
            </Show>
            <p class="text-txt-muted">
              Names and headers checked {new Date(props.state.checkedAt!).toLocaleTimeString()}. Payloads
              require separate verification.
            </p>
            <Show when={props.state.changedSinceScan}>
              <p class="text-warning">
                The inventory changed. Rescan the evidence folder and recheck hashes.
              </p>
            </Show>
            <details open={partIssue(v())}>
              <summary class="text-accent cursor-pointer">
                Inspect parts · {parts().length.toLocaleString()}
              </summary>
              <Show when={parts().some((p) => p.issue)}>
                <label class="flex gap-1 my-2 items-center">
                  <input
                    type="checkbox"
                    checked={issues()}
                    onChange={(e) => setIssues(e.currentTarget.checked)}
                  />
                  Issues only
                </label>
              </Show>
              <ul class="max-h-56 overflow-auto divide-y divide-border select-text">
                <For each={shown().slice(0, limit())}>
                  {(p) => (
                    <li class="py-1.5">
                      <div class="flex flex-wrap justify-between gap-1">
                        <span class="break-all" title={p.path}>
                          {p.path.split(/[\\/]/).pop()}
                        </span>
                        <span class="text-txt-secondary">{p.size == null ? "—" : formatBytes(p.size)}</span>
                      </div>
                      <Show when={p.issue}>
                        <p class="text-warning">{p.issue}</p>
                      </Show>
                    </li>
                  )}
                </For>
              </ul>
              <Show when={shown().length > limit()}>
                <button class="text-accent" onClick={() => setLimit((n) => n + 50)}>
                  Show more parts
                </button>
              </Show>
            </details>
          </>
        )}
      </Show>
    </section>
  );
}
