import { For, Show, createEffect, createSignal, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { isMac, isTauri } from "../../utils/platform";
import { getBasename } from "../../utils/pathUtils";
import { examinationTerm } from "../examination/navigation";
import type { SearchFilter, SearchResult } from "./types";

export interface PageHit {
  containerPath: string;
  path: string;
  size: number;
  itemAddr?: number | null;
  dataAddr?: number | null;
  page: number;
  excerpt: string;
}

export function pageTerm(raw: string, filter: SearchFilter) {
  if (
    filter.source === "records" ||
    filter.searchContent === false ||
    filter.caseSensitive ||
    filter.useRegex ||
    filter.sizeRange ||
    filter.dateRange ||
    (filter.fileTypes?.length &&
      !filter.fileTypes.some((type) => /^\.?pdf$/i.test(type))) ||
    (filter.matchMode &&
      !["standard", "phrase", "substring"].includes(filter.matchMode))
  )
    return "";
  // Literal modes never interpret search operators or field prefixes.
  if (filter.matchMode === "phrase" || filter.matchMode === "substring") return raw.trim();
  if (/\b(?:coverage:(?!ocr\b)|extension:(?!pdf\b))/i.test(raw)) return "";
  const plain = raw
    .replace(/\b(?:coverage:ocr|extension:pdf)\s+AND\s+/gi, "")
    .replace(/\s+AND\s+(?:coverage:ocr|extension:pdf)\b/gi, "");
  if (/\b(?:AND|NOT|OR)\b/i.test(plain) || /^(?!content:)\w+:/i.test(plain))
    return "";
  return examinationTerm(plain);
}

export function pageResult(row: PageHit): SearchResult {
  return {
    id:
      "pdf-page:" +
      JSON.stringify([row.containerPath, row.path, row.itemAddr, row.page]),
    path: row.path,
    containerPath: row.containerPath,
    size: row.size,
    name: getBasename(row.path),
    coverage: "ocr",
    matchType: "content",
    pageNumber: row.page,
    isDir: false,
    score: 1,
    pageAddress: { dataAddr: row.dataAddr, itemAddr: row.itemAddr },
  };
}

export function useRecognizedPages(
  request: () =>
    | {
        query: string;
        filters: SearchFilter;
        sources: string[];
        revision: number;
      }
    | undefined,
) {
  const [result, setResult] = createSignal<PageHit[]>([]);
  const [offset, setOffset] = createSignal(0);
  const [pending, setPending] = createSignal(false);
  const [warning, setWarning] = createSignal(false);
  let prior = "";
  createEffect(() => {
    const options = request();
    const term = options && pageTerm(options.query, options.filters);
    const path = options?.filters.containerPath;
    const sources = path ? [path] : options?.sources;
    const key = JSON.stringify([term, sources, options?.revision]);
    if (key !== prior) {
      prior = key;
      setOffset(0);
    }
    let current = true;
    onCleanup(() => {
      current = false;
    });
    setResult([]);
    setWarning(false);
    setPending(false);
    if (!isTauri || !isMac || !term || !sources?.length) return;
    setPending(true);
    invoke<PageHit[]>("search_recognized_pages", {
      term,
      sources,
      offset: offset(),
    })
      .then((rows) => {
        if (current) setResult(rows);
      })
      .catch(() => {
        if (current) setWarning(true);
      })
      .finally(() => {
        if (current) setPending(false);
      });
  });
  return { result, offset, setOffset, pending, warning };
}

export function RecognizedPages(props: {
  pages: ReturnType<typeof useRecognizedPages>;
  select: (hit: SearchResult) => void;
}) {
  const pages = props.pages;
  return (
    <>
      <Show when={pages.warning()}>
        <p class="text-xs text-warning p-2">
          Saved OCR pages could not be checked. Open the PDF to check
          recognition.
        </p>
      </Show>
      <Show when={pages.pending()}>
        <p class="text-xs p-2" role="status">
          Searching saved OCR pages…
        </p>
      </Show>
      <Show when={pages.result().length}>
        <section
          aria-label="Matching OCR pages"
          class="border-b border-border p-3 space-y-1"
        >
          <div class="flex items-center justify-between gap-2 text-xs">
            <strong>Recognized PDF pages</strong>
            <span class="text-txt-muted">
              Separate from file results · verify original
            </span>
          </div>
          <div class="max-h-40 overflow-auto">
            <For each={pages.result().slice(0, 20)}>
              {(row) => (
                <button
                  class="block w-full text-left p-2 hover:bg-bg-hover text-xs"
                  onClick={() => props.select(pageResult(row))}
                >
                  <span class="block text-accent break-all">
                    {getBasename(row.containerPath)} → {row.path} · Page{" "}
                    {row.page}
                  </span>
                  <span class="line-clamp-2 text-txt-secondary">
                    {row.excerpt}
                  </span>
                </button>
              )}
            </For>
          </div>
          <Show when={pages.offset() || pages.result().length > 20}>
            <div class="flex justify-between items-center text-xs">
              <button
                class="btn-sm"
                disabled={pages.offset() === 0}
                onClick={() => pages.setOffset((n) => n - 20)}
              >
                Previous OCR pages
              </button>
              <span>
                {pages.offset() + 1}–
                {pages.offset() + Math.min(20, pages.result().length)}
              </span>
              <button
                class="btn-sm"
                disabled={pages.result().length <= 20}
                onClick={() => pages.setOffset((n) => n + 20)}
              >
                Next OCR pages
              </button>
            </div>
          </Show>
        </section>
      </Show>
    </>
  );
}
