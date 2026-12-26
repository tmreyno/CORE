import {
  For,
  Show,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  onMount,
  useContext,
} from "solid-js";
import {
  pageExamination,
  type PageDocument,
  type PageReport,
  type PageText,
} from "../api/pageExamination";
import { buildEvidenceSourceInput } from "@/features/evidence/model/evidenceSourceInput";
import { PdfViewer } from "@/features/viewers/components/PdfViewer";
import { documentKey, ViewerContext } from "@/features/workspace/components/investigation/viewerMemory";
import type { ExaminationProps } from "./types";

function searchTerm(query?: string) {
  const text =
    query
      ?.trim()
      .replace(/^content:/i, "")
      .replace(/^"(.*)"$/, "$1") ?? "";
  return /^coverage:/i.test(text) ? "" : text.slice(0, 240);
}

function pageNumber(id?: string) {
  const value = Number(id?.match(/^page:(\d+)$/)?.[1]);
  return Number.isSafeInteger(value) && value > 0 ? value : undefined;
}

// Keep source markup literal. OCR often wraps a phrase across multiple lines.
function highlight(text: string, term: string) {
  if (!term) return [text];
  const words = term.split(/\s+/).map((word) => word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  return text.split(new RegExp("(" + words.join("\\s+") + ")", "giu"));
}

export default function PageExaminer(props: ExaminationProps) {
  return (
    <Show when={props.entry} keyed>
      {(entry) => <PageReview {...props} entry={entry} />}
    </Show>
  );
}

function PageReview(props: ExaminationProps) {
  const source = createMemo(() => buildEvidenceSourceInput(null, props.entry));
  const [doc, setDoc] = createSignal<PageDocument>();
  const saved = useContext(ViewerContext)?.get(documentKey(props.entry.entryPath, source()));
  const [page, setPage] = createSignal(pageNumber(props.initialId) ?? (saved?.page || 1));
  const [first, setFirst] = createSignal(1);
  const [last, setLast] = createSignal(3);
  const [redo, setRedo] = createSignal(false);
  const [value, setValue] = createSignal(searchTerm(props.query));
  const [term, setTerm] = createSignal(value());
  const [offset, setOffset] = createSignal(0);
  const [report, setReport] = createSignal<PageReport>();
  const [text, setText] = createSignal<PageText | null>();
  const [revision, setRevision] = createSignal(0);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal("");
  const [narrow, setNarrow] = createSignal(false);
  const [readingText, setReadingText] = createSignal(false);
  const cache = () => report()?.cache;
  const job = () => report()?.job;
  const own = () => (job()?.id === doc()?.id ? job() : null);
  const running = () => !!job()?.running || busy();
  const processed = () => (cache()?.recognized ?? 0) + (cache()?.empty ?? 0);
  const valid = () =>
    Number.isInteger(first()) &&
    Number.isInteger(last()) &&
    first() >= 1 &&
    first() <= last() &&
    last() <= (doc()?.pageCount ?? 0) &&
    last() - first() < 250;
  const parts = createMemo(() => highlight(text()?.text ?? "", term()));
  let body!: HTMLDivElement;
  let excerpt!: HTMLDivElement;
  let disposed = false;
  let serial = 0;
  let poll: ReturnType<typeof setTimeout> | undefined;
  let debounce: ReturnType<typeof setTimeout> | undefined;
  let pendingMatch = !!term() && !pageNumber(props.initialId);

  function goTo(number: number) {
    pendingMatch = false;
    setPage(number);
  }

  async function refresh(initial = false) {
    const current = doc();
    if (!current || disposed) return;
    clearTimeout(poll);
    const request = ++serial;
    try {
      const result = await pageExamination.status(current.id, term(), offset());
      if (disposed || serial !== request) return;
      const previous = own();
      setReport(result);
      const row = result.cache;
      if (pendingMatch && row.hits.length) goTo(row.hits[0].page);
      if (own()?.processed !== previous?.processed || (previous?.running && !own()?.running))
        setRevision((v) => v + 1);
      if (result.job?.running) {
        poll = setTimeout(() => void refresh(), 1200);
      } else if (
        initial &&
        pendingMatch &&
        !own()?.cancelled &&
        row.sampled < Math.min(current.pageCount, 3)
      ) {
        // Resolve the existing index's three-page sample to a specific page.
        // Deeper recognition is always an explicit range selection.
        await recognize();
      }
    } catch (e) {
      if (!disposed && serial === request) setError(String(e));
    }
  }

  async function open() {
    setError("");
    try {
      const info = await pageExamination.open(props.entry);
      if (disposed) return;
      setDoc(info);
      setPage((p) => Math.min(p, info.pageCount));
      const start = pendingMatch ? 1 : page();
      setFirst(start);
      setLast(start > 1 ? start : Math.min(info.pageCount, 3));
      await refresh(true);
    } catch (e) {
      if (!disposed) setError(String(e));
    }
  }

  async function recognize() {
    const current = doc();
    if (!current || !valid() || running()) return;
    setBusy(true);
    setError("");
    pendingMatch = !!term();
    try {
      await pageExamination.recognize(current.id, first(), last(), redo());
      if (!disposed) {
        setRevision((v) => v + 1);
        await refresh();
      }
    } catch (e) {
      if (!disposed) setError(String(e));
    } finally {
      if (!disposed) setBusy(false);
    }
  }

  async function stop() {
    try {
      await pageExamination.cancel(doc()!.id);
      await refresh();
    } catch (e) {
      if (!disposed) setError(String(e));
    }
  }

  function find(query: string, delay = 0) {
    clearTimeout(debounce);
    setValue(query);
    pendingMatch = false;
    debounce = setTimeout(() => {
      setTerm(query.trim());
      setOffset(0);
      pendingMatch = !!term();
      void refresh();
    }, delay);
  }

  function moveList(delta: number) {
    setOffset((n) => Math.max(0, n + delta));
    pendingMatch = !!term();
    void refresh();
  }

  function bookmark() {
    const raw = text()?.text ?? "";
    const match = parts().length > 1 ? parts()[0].length : 0;
    const start = Math.max(0, match - 110);
    const quote = raw.slice(start, start + 420).trim();
    props.onBookmark({
      id: "page:" + page(),
      kind: "page",
      title: props.entry.name + " · Page " + page(),
      description: quote
        ? "Page " +
          page() +
          " · OCR excerpt (verify against the original)\n" +
          (start ? "…" : "") +
          quote +
          (raw.length > start + 420 ? "…" : "")
        : "Original PDF · Page " + page(),
    });
  }

  onMount(() => {
    void open();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver((entries) => setNarrow(entries[0].contentRect.width < 640));
    observer.observe(body);
    onCleanup(() => observer.disconnect());
  });
  onCleanup(() => {
    disposed = true;
    clearTimeout(poll);
    clearTimeout(debounce);
  });
  createEffect(
    on(
      [() => props.initialId, () => props.query],
      ([id, query]) => {
        // An explicit saved page takes priority over the first hit, even when a
        // pending debounce or an older status request belongs to the same PDF.
        clearTimeout(debounce);
        const target = pageNumber(id);
        const nextTerm = searchTerm(query);
        setValue(nextTerm);
        setTerm(nextTerm);
        setOffset(0);
        pendingMatch = !target && !!nextTerm;
        if (target) goTo(target);
        void refresh();
      },
      { defer: true },
    ),
  );

  createEffect(
    on([doc, page, revision], ([file, number]) => {
      if (!file) return;
      let stale = false;
      onCleanup(() => {
        stale = true;
      });
      void pageExamination
        .text(file.id, number)
        .then((result) => {
          if (!stale)
            setText((previous) =>
              previous?.text === result?.text && previous?.status === result?.status && previous !== undefined
                ? previous
                : result,
            );
        })
        .catch((e) => {
          if (!stale) setError(String(e));
        });
    }),
  );
  createEffect(on(page, () => setText(undefined)));
  createEffect(
    on([parts, narrow, readingText], () =>
      queueMicrotask(() => {
        if (!disposed && excerpt) {
          const mark = excerpt.querySelector("mark");
          excerpt.scrollTop = mark ? Math.max(0, mark.offsetTop - 28) : 0;
        }
      }),
    ),
  );

  return (
    <div class="flex h-full min-h-0 min-w-0 flex-col bg-bg text-xs text-txt">
      <div class="flex flex-wrap items-center gap-2 border-b border-border bg-bg-toolbar px-3 py-2">
        <Show
          when={doc()}
          fallback={
            <Show when={!error()}>
              <span role="status">
                {props.entry.size > 10 * 1024 ** 2
                  ? "Verifying the full PDF before saving recognized pages…"
                  : "Checking PDF and saved pages…"}
              </span>
            </Show>
          }
        >
          <label class="flex items-center gap-1">
            From
            <input
              type="number"
              class="w-16 rounded border border-border bg-bg-secondary px-1 py-1"
              min="1"
              max={doc()?.pageCount}
              value={first()}
              disabled={running()}
              onInput={(e) => setFirst(e.currentTarget.valueAsNumber)}
            />
          </label>
          <label class="flex items-center gap-1">
            to
            <input
              type="number"
              class="w-16 rounded border border-border bg-bg-secondary px-1 py-1"
              min={first()}
              max={doc()?.pageCount}
              value={last()}
              disabled={running()}
              onInput={(e) => setLast(e.currentTarget.valueAsNumber)}
            />
          </label>
          <button
            class="text-accent hover:underline"
            disabled={running()}
            onClick={() => {
              setFirst(page());
              setLast(page());
            }}
          >
            This page
          </button>
          <Show when={doc()!.pageCount <= 250}>
            <button
              class="text-accent hover:underline"
              disabled={running()}
              onClick={() => {
                setFirst(1);
                setLast(doc()!.pageCount);
              }}
            >
              All pages
            </button>
          </Show>
          <label class="flex items-center gap-1">
            <input
              type="checkbox"
              checked={redo()}
              disabled={running()}
              onChange={(e) => setRedo(e.currentTarget.checked)}
            />
            Redo saved pages
          </label>
          <Show
            when={own()?.running}
            fallback={
              <button class="btn-sm-primary px-2 py-1" disabled={!valid() || running()} onClick={recognize}>
                Recognize pages
              </button>
            }
          >
            <button class="btn-sm" disabled={own()?.cancelled} onClick={stop}>
              {own()?.cancelled ? "Stopping…" : "Stop after page"}
            </button>
          </Show>
          <Show when={!valid()}>
            <span role="alert" class="text-warning">
              Choose 1–250 pages within this PDF.
            </span>
          </Show>
        </Show>
      </div>
      <Show when={error()}>
        <div
          role="alert"
          class="max-h-24 overflow-auto break-words border-b border-border px-3 py-2 text-warning"
        >
          {error()}{" "}
          <button
            class="text-accent"
            onClick={() => {
              setError("");
              void open();
            }}
          >
            Retry
          </button>
        </div>
      </Show>
      <Show when={own()}>
        {(progress) => (
          <div role="status" class="border-b border-border px-3 py-1.5 text-txt-secondary">
            <Show
              when={progress().running}
              fallback={
                <span>
                  {progress().cancelled ? "Stopped" : progress().error ? "Stopped early" : "Finished"} ·{" "}
                  {progress().processed} {progress().processed === 1 ? "page" : "pages"} checked
                  {progress().skipped ? " · " + progress().skipped + " already saved" : ""}
                  {progress().failed ? " · " + progress().failed + " failed" : ""} {progress().error}
                </span>
              }
            >
              <progress
                class="mr-2 h-1.5 w-20"
                max={progress().last - progress().first + 1}
                value={progress().processed}
              />
              Page {progress().current} of {progress().last} · {progress().processed} checked · You can keep
              reviewing.
              <Show when={progress().processed === 0}> First use can take up to 3 minutes.</Show>
            </Show>
          </div>
        )}
      </Show>
      <Show when={job()?.running && !own()}>
        <div role="status" class="px-3 py-1.5">
          OCR is running on another PDF in this window.
        </div>
      </Show>
      <Show when={narrow()}>
        <div
          role="group"
          aria-label="Page view"
          class="flex flex-wrap items-center gap-1 border-b border-border px-2 py-1"
        >
          <button
            class="btn-sm aria-pressed:bg-accent/20 aria-pressed:text-accent"
            aria-pressed={!readingText()}
            onClick={() => setReadingText(false)}
          >
            PDF · {page()}
          </button>
          <button
            class="btn-sm aria-pressed:bg-accent/20 aria-pressed:text-accent"
            aria-pressed={readingText()}
            onClick={() => setReadingText(true)}
          >
            Recognized text
            <Show when={term() ? cache() : undefined}>
              {(rows) => (
                <span>
                  {" "}
                  · {rows().matches} {rows().matches === 1 ? "hit" : "hits"}
                </span>
              )}
            </Show>
          </button>
          <button class="ml-auto text-accent hover:underline" onClick={bookmark}>
            Bookmark page
          </button>
        </div>
      </Show>
      <div ref={body} class="relative flex min-h-0 min-w-0 flex-1">
        {/* Keep the canvas mounted and sized while the text covers it. */}
        <div
          class="min-h-0 min-w-0 flex-1 overflow-hidden"
          classList={{ invisible: narrow() && readingText() }}
        >
          <PdfViewer
            path={props.entry.entryPath}
            source={source()}
            focusPage={page()}
            onPageChange={(n) => {
              if (n !== page()) goTo(n);
            }}
            collapseThumbnails
          />
        </div>
        <aside
          aria-label="Recognized pages"
          class="flex min-h-0 flex-col gap-2 overflow-auto border-border bg-bg-panel p-3"
          classList={{
            "w-[36%] min-w-[255px] max-w-[400px] border-l": !narrow(),
            "absolute inset-0": narrow(),
            invisible: narrow() && !readingText(),
          }}
        >
          <Show when={doc()}>
            <div class="text-txt-secondary">
              {processed()} of {doc()?.pageCount} pages checked
              {cache()?.empty ? " · " + cache()?.empty + " without text" : ""}
              {cache()?.failed ? " · " + cache()?.failed + " failed" : ""}
            </div>
            <input
              type="search"
              class="min-w-0 shrink-0 rounded border border-border bg-bg px-2 py-1.5"
              placeholder="Find in recognized pages"
              aria-label="Find in recognized pages"
              maxlength={240}
              value={value()}
              onInput={(e) => find(e.currentTarget.value, 200)}
              onKeyDown={(e) => {
                if (e.key === "Enter") find(e.currentTarget.value);
              }}
            />
            <Show when={cache()}>
              {(rows) => (
                <div class="shrink-0">
                  <div class="flex flex-wrap items-center gap-2 text-txt-secondary">
                    <span>
                      {term()
                        ? rows().matches + (rows().matches === 1 ? " matching page" : " matching pages")
                        : "Saved pages"}
                    </span>
                    <Show when={offset() || rows().matches > 24}>
                      <button
                        class="text-accent disabled:opacity-40"
                        disabled={!offset()}
                        onClick={() => moveList(-24)}
                      >
                        Previous
                      </button>
                      <button
                        class="text-accent disabled:opacity-40"
                        disabled={offset() + 24 >= rows().matches}
                        onClick={() => moveList(24)}
                      >
                        Next
                      </button>
                    </Show>
                  </div>
                  <div class="mt-1 flex max-h-24 flex-wrap gap-1 overflow-y-auto">
                    <For each={rows().hits}>
                      {(hit) => (
                        <button
                          class="min-w-7 rounded border border-border px-1.5 py-1 hover:bg-bg-hover"
                          classList={{
                            "bg-accent/20 text-accent": page() === hit.page,
                            "text-warning": !["ocr", "ocr_empty"].includes(hit.status),
                          }}
                          aria-label={"Go to page " + hit.page}
                          aria-current={page() === hit.page ? "page" : undefined}
                          title={
                            hit.status === "ocr"
                              ? "Recognized text"
                              : hit.status === "ocr_empty"
                                ? "No text detected"
                                : "Recognition failed"
                          }
                          onClick={() => goTo(hit.page)}
                        >
                          {hit.page}
                        </button>
                      )}
                    </For>
                  </div>
                  <Show when={term() && !rows().matches && !running() && processed() < doc()!.pageCount}>
                    <p class="text-txt-muted">
                      Only saved text was searched. Recognize more pages to extend coverage.
                    </p>
                  </Show>
                </div>
              )}
            </Show>
          </Show>
          <div class="flex flex-wrap items-center justify-between gap-1 border-t border-border pt-2">
            <strong class="font-medium">Page {page()}</strong>
            <Show when={!narrow()}>
              <button class="text-accent hover:underline" onClick={bookmark}>
                Bookmark page
              </button>
            </Show>
          </div>
          <Show
            when={text()?.status === "ocr"}
            fallback={
              <p class="text-txt-muted">
                {text() === undefined && doc()
                  ? "Loading saved text…"
                  : !text()
                    ? "Choose a range and recognize pages to search scans."
                    : text()?.status === "ocr_empty"
                      ? "No text detected on this page."
                      : "Recognition failed. Retry this page."}
              </p>
            }
          >
            <p class="text-txt-muted">Verify OCR against the original, especially handwriting and symbols.</p>
            <div
              ref={excerpt}
              tabIndex={0}
              aria-label="Recognized page text"
              class="relative min-h-20 flex-1 select-text overflow-auto whitespace-pre-wrap break-words rounded bg-bg p-2 leading-relaxed"
            >
              {parts().map((part, index) =>
                index % 2 ? <mark class="bg-accent/30 text-accent">{part}</mark> : part,
              )}
            </div>
          </Show>
        </aside>
      </div>
    </div>
  );
}
