import { createEffect, createMemo, createSignal, For, Show, useContext } from "solid-js";
import { ad1VerifyEmbedded } from "@/features/viewers/api/native";
import {
  errorText,
  IntegrityContext,
  inventoryChanged,
  partIssue,
  type EmbeddedFailure,
  type EmbeddedResult,
} from "@/features/integrity/integrity";

export function describeFailure(row: EmbeddedFailure) {
  return [
    row.reason,
    row.segment != null && row.physicalOffset != null
      ? `Block starts in part ${row.segment} at byte ${row.physicalOffset}`
      : "",
    row.logicalOffset != null ? `AD1 logical offset ${row.logicalOffset}` : "",
    row.fileOffset != null ? `File offset ${row.fileOffset}` : "",
  ]
    .filter(Boolean)
    .join(" · ");
}

function ReadFailures(props: {
  failures: EmbeddedFailure[];
  initialFilter?: string;
  open?: (issue: EmbeddedFailure) => void;
  bookmark?: (issue: EmbeddedFailure) => void;
}) {
  const [filter, setFilter] = createSignal("");
  const [limit, setLimit] = createSignal(20);
  createEffect(() => {
    setFilter(props.initialFilter ?? "");
    setLimit(20);
  });
  const visible = createMemo(() => {
    const term = filter().trim().toLowerCase();
    return term
      ? props.failures.filter((f) => (f.path + " " + describeFailure(f)).toLowerCase().includes(term))
      : props.failures;
  });
  return (
    <div class="mt-2 space-y-2">
      <p class="text-txt-secondary">
        Locations identify the start of the first failing block. A block can continue in the next part.
      </p>
      <input
        type="search"
        aria-label="Filter unreadable files"
        placeholder="Find a file, part or byte offset"
        class="w-full rounded border border-border bg-bg-secondary p-2"
        value={filter()}
        onInput={(e) => {
          setFilter(e.currentTarget.value);
          setLimit(20);
        }}
      />
      <div class="text-txt-muted" role="status">
        {visible().length} of {props.failures.length} listed
      </div>
      <ul class="space-y-2 max-h-80 overflow-y-auto select-text">
        <For each={visible().slice(0, limit())} fallback={<li>No matching read errors.</li>}>
          {(row) => (
            <li class="space-y-1 border-t border-border py-2">
              <strong class="break-all">{row.path}</strong>
              <p class="break-words">{row.reason}</p>
              <dl class="grid grid-cols-2 gap-1 text-txt-secondary tabular-nums">
                <For
                  each={
                    [
                      ["Part", row.segment],
                      ["Byte in part", row.physicalOffset],
                      ["AD1 logical offset", row.logicalOffset],
                      ["File offset", row.fileOffset],
                    ] as const
                  }
                >
                  {([key, n]) => (
                    <Show when={n != null}>
                      <div>
                        <dt>{key}</dt>
                        <dd class="select-all font-mono text-txt break-all">{n}</dd>
                      </div>
                    </Show>
                  )}
                </For>
              </dl>
              <Show
                when={row.itemAddr > 0 && [row.itemAddr, row.dataAddr, row.size].every(Number.isSafeInteger)}
              >
                <div class="flex flex-wrap gap-3">
                  <Show when={props.bookmark}>
                    <button
                      type="button"
                      class="text-accent hover:underline"
                      onClick={() => props.bookmark?.(row)}
                    >
                      Bookmark issue
                    </button>
                  </Show>
                  <Show when={props.open}>
                    <button
                      type="button"
                      class="text-accent hover:underline"
                      onClick={() => props.open?.(row)}
                    >
                      Inspect file
                    </button>
                  </Show>
                </div>
              </Show>
            </li>
          )}
        </For>
      </ul>
      <Show when={visible().length > limit()}>
        <button class="text-accent" onClick={() => setLimit((n) => n + 20)}>
          Show more files
        </button>
      </Show>
    </div>
  );
}

/** In a project the inspector and integrity workspace share the same running job and results. */
export function Ad1EmbeddedCheck(props: {
  path: string;
  busy: boolean;
  unavailable?: boolean;
  initialFilter?: string;
  open?: (row: EmbeddedFailure) => void;
  bookmark?: (row: EmbeddedFailure) => void;
}) {
  const review = useContext(IntegrityContext);
  const state = () => review?.get(props.path);
  const [local, setLocal] = createSignal<{ checking?: boolean; result?: EmbeddedResult; error?: string }>({});
  const checking = () => (review ? state()?.verifying : local().checking);
  const result = () => (review ? state()?.check?.result : local().result);
  const error = () => (review ? state()?.check?.error : local().error);
  const stale = () => {
    const s = state();
    return (
      !!props.unavailable ||
      (!!s && (inventoryChanged(s) || !!s.scanError || (!!s.inventory && partIssue(s.inventory))))
    );
  };
  const current = () => !props.busy && !stale() && !state()?.historical && !state()?.scanning;
  const disabled = () => !!(checking() || props.busy || review?.running() || review?.blocked());
  async function verify() {
    if (disabled()) return;
    if (review) return review.verify(props.path);
    setLocal({ checking: true });
    try {
      setLocal({ result: await ad1VerifyEmbedded<EmbeddedResult>({ path: props.path }) });
    } catch (e) {
      setLocal({ error: errorText(e) });
    }
  }
  return (
    <section
      class="space-y-2 rounded-lg border border-border p-3 text-sm min-w-0"
      aria-label="Embedded file verification"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <h4 class="font-semibold">Embedded files</h4>
        <button type="button" class="btn-sm" disabled={disabled()} onClick={verify}>
          {checking()
            ? "Checking embedded files…"
            : result()
              ? "Recheck embedded files"
              : "Verify embedded files"}
        </button>
      </div>
      <p class="text-xs text-txt-secondary">
        Checks whole files with stored MD5 or SHA-1 values, including blocks skipped during indexing.
        Acquisition verification is separate.
      </p>
      <Show
        when={!checking()}
        fallback={
          <p role="status" class="text-xs text-accent">
            Reading files. You can keep reviewing this project.
          </p>
        }
      >
        <Show when={state()?.check?.at}>
          {(at) => (
            <p class="text-xs text-txt-muted">
              {state()?.historical || stale() ? "Previous check" : "Checked"} ·{" "}
              {new Date(at()).toLocaleString()}
            </p>
          )}
        </Show>
        <Show when={error()}>
          <p role="status" class="text-warning break-words">
            Verification incomplete. {error()}
          </p>
        </Show>
        <Show when={result()} keyed>
          {(check) => (
            <>
              <Show when={state()?.historical || stale()}>
                <p class="text-warning text-xs">
                  {stale() ? "Segments changed or unavailable." : "Saved result from an earlier session."}{" "}
                  Recheck to confirm the current files.
                </p>
              </Show>
              <div role="status" class="space-y-1">
                <Show when={check.unreadable}>
                  <p class="text-warning">Verification incomplete. Unreadable files — {check.unreadable}</p>
                </Show>
                <p
                  classList={{
                    "text-warning":
                      !!check.unreadable || !!check.mismatched || !!check.noDigest || !check.matched,
                  }}
                >
                  {check.matched} matched · {check.mismatched} mismatched · {check.noDigest} without a stored
                  digest
                </p>
                <p class="text-xs text-txt-secondary">
                  Compared {check.md5Checked} MD5 and {check.sha1Checked} SHA-1 values.
                </p>
              </div>
              <Show when={check.unreadable}>
                <details class="mt-1 text-xs" open={!!props.initialFilter || check.unreadable <= 5}>
                  <summary class="cursor-pointer text-accent">
                    Read errors · {check.failures?.length || check.readErrors?.length || 0} of{" "}
                    {check.unreadable} files
                  </summary>
                  <Show
                    when={check.failures?.length}
                    fallback={
                      <ul class="mt-1 max-h-44 overflow-y-auto space-y-1 select-text">
                        <For each={check.readErrors}>
                          {(reason) => <li class="border-t border-border py-1 break-all">{reason}</li>}
                        </For>
                      </ul>
                    }
                  >
                    <ReadFailures
                      failures={check.failures!}
                      initialFilter={props.initialFilter}
                      open={current() ? props.open : undefined}
                      bookmark={current() ? props.bookmark : undefined}
                    />
                  </Show>
                </details>
              </Show>
              <Show when={check.examples.length}>
                <p class="text-warning break-all">Mismatched files include {check.examples.join(", ")}</p>
              </Show>
            </>
          )}
        </Show>
      </Show>
    </section>
  );
}
