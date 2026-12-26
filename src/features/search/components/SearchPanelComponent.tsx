// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * SearchPanel — modal search overlay with debounced input,
 * keyboard navigation, filters, history, and result list.
 */

import { batch, createSignal, createEffect, Show, For, onMount, onCleanup, on, untrack } from "solid-js";
import { CoreSpinner } from "@core-suite/icons";
import { makeEventListener } from "@solid-primitives/event-listener";
import {
  HiOutlineMagnifyingGlass,
  HiOutlineXMark,
  HiOutlineAdjustmentsHorizontal,
  HiOutlineClock,
} from "@/shared/components/icons";
import { Kbd, ModifierKeys } from "@/shared/components/ui/Kbd";
import { save } from "@tauri-apps/plugin-dialog";
import { exportSearchResults } from "../api/search";
import { isMac } from "@/utils/platform";
import { RecognizedPages, useRecognizedPages } from "./RecognizedPages";
import { EvidenceCoverage } from "./EvidenceCoverage";
import { SearchFilters } from "./SearchFilters";
import { SearchHistory } from "./SearchHistory";
import { SearchResultItem } from "./SearchResultItem";
import { SearchEmptyStates } from "./SearchEmptyStates";
import { useSearch } from "../hooks/useSearch";
import { IndexControls, indexingLabel } from "./IndexControls";
import type { EvidencePage, SearchFilter, SearchPanelProps } from "../types";
import { logger } from "@/utils/logger";

const log = logger.scope("SearchPanel");

export function SearchPanel(props: SearchPanelProps) {
  // Save As and copied projects can keep the same ID. A new examiner session
  // also owns a fresh set of pending requests, recent queries and selections.
  const owner = () => JSON.stringify([props.projectKey, props.projectPath, props.sessionId]);
  // The loader ends the outgoing session before rebinding the database and
  // publishing a new session. Never issue queries during that gap.
  return <Show keyed when={(!props.projectKey || props.sessionId !== null) && owner()}>{key =>
    <SessionSearchPanel {...props} isOwner={() => owner() === key} />
  }</Show>;
}

function SessionSearchPanel(props: SearchPanelProps & { isOwner: () => boolean }) {
  let resultsRef: HTMLDivElement | undefined;
  let inputRef: HTMLInputElement | undefined;
  const projectId = untrack(() => props.projectKey);
  let disposed = false;
  onCleanup(() => { disposed = true; });
  const currentProject = () => !disposed && props.isOwner();
  const saved = untrack(() => props.resumeSearch?.saved);
  const search = useSearch({
    // Legacy ID-only keys cannot distinguish two copies or examiners. Desktop
    // projects restore explicit saves from the manifest and keep recents local.
    legacySavedKey: projectId && !props.projectPath && props.sessionId === undefined ? "core-search-" + projectId : undefined,
    saved: saved ? (projectId && saved.projectId === projectId ? saved.items : []) : undefined,
    onSavedChange: () => { if (projectId && currentProject()) props.onSearchChange?.("saved"); },
  });
  const [checked, setChecked] = createSignal(new Set<string>());
  let scroll = 0;
  let cached = "";
  const [sourceVersion, setSourceVersion] = createSignal(0);
  createEffect(() => { void props.sources; setSourceVersion(version => version + 1); });
  const scope = () => search.filters().containerPath ?? search.filters().source ?? "all";
  const [coverageWarning, setCoverageWarning] = createSignal("");
  const [queryFailed, setQueryFailed] = createSignal(false);
  const [retry, setRetry] = createSignal(0);
  const [showFilters, setShowFilters] = createSignal(false);
  const [showHistory, setShowHistory] = createSignal(false);
  const [selectedIndex, setSelectedIndex] = createSignal(0);

  let resume = untrack(() => props.resumeSearch && (!saved || saved.projectId === projectId)
    ? { ...props.resumeSearch } : undefined);
  if (resume) {
    search.setFilters(resume.filters);
    search.setQuery(resume.query);
    setShowFilters(resume.expanded);
  }
  const missingScope = () => !!search.filters().containerPath && !!props.sources &&
    !props.sources.includes(search.filters().containerPath!);
  props.registerSearch?.(() => ({
    query: search.query(), filters: search.filters(), expanded: showFilters(),
    saved: projectId ? { projectId, items: search.savedSearches() } : undefined,
    pages: resume?.pages?.length ? resume.pages : [...previous,position()].filter(p=>p.cursor).slice(-50),
    scroll: resume?.scroll ?? scroll,
    resultId: resume?.resultId ?? search.results()[selectedIndex()]?.id,
  }));
  createEffect(on([search.query, search.filters,showFilters], () => {
    resume = undefined;
    props.onSearchChange?.();
  }, {defer:true}));

  // Focus input when opened
  createEffect(() => {
    if (props.isOpen) {
      queueMicrotask(() => {
        inputRef?.focus();
        if (resultsRef) resultsRef.scrollTop = scroll;
      });
    }
  });

  // Apply initialQuery when panel opens with one
  createEffect(() => {
    if (props.isOpen && props.initialQuery) {
      if (props.initialSource) {
        search.setFilters({ source: "evidence", containerPath: props.initialSource, matchMode: "standard", searchContent: true });
        setShowFilters(false);
      }
      search.setQuery(props.initialQuery);
      props.onInitialQueryConsumed?.();
    }
  });

  // Project records use the project database independently of evidence indexing.
  const usesEvidence = () => search.filters().source !== "records";
  const blocked = () => usesEvidence() && props.searchIndex?.queryBlocked?.();
  const waitingForIndex = () => usesEvidence() && (props.searchIndex?.opening() || props.searchIndex?.indexing());

  // Perform search when debounced query changes
  let request = 0;
  // Keep only the current page of hits. Prior cursors allow backward navigation.
  type Position = { cursor?: string; start: number };
  const [position, setPosition] = createSignal<Position>({ start: 0 });
  const [page, setPage] = createSignal<EvidencePage>();
  const [exporting, setExporting] = createSignal(false);
  const [exportMessage, setExportMessage] = createSignal("");
  const pages = useRecognizedPages(() =>
    props.isOpen && props.searchIndex?.indexReady() && usesEvidence() && !blocked() && !waitingForIndex() &&
    !missingScope() && search.query() === search.debouncedQuery()
      ? { query: search.debouncedQuery(), filters: search.filters(), sources: props.sources ?? [], revision: retry() }
      : undefined);
  const coverage = () => props.searchIndex?.stats()?.coverage;
  const contentRequested = () => props.searchIndex?.stats()?.contentRequested
    ?? (!!props.searchIndex?.stats()?.contentIndexedDocs || !!coverage()?.counts?.unreadable);
  const limited = () => usesEvidence() && (
    !!props.searchIndex?.indexError() || coverage()?.inventoryRecorded === false
    || coverage()?.status === "unavailable"
    || (!!coverage() && search.filters().searchContent !== false && coverage()?.status !== "indexed"));
  const [beforeCoverage, setBeforeCoverage] = createSignal<{ query: string; filters: SearchFilter; expanded: boolean }>();
  function inspectCoverage(key: string) {
    batch(() => {
      if (!beforeCoverage()) {
        setBeforeCoverage({ query: search.query(), filters: search.filters(), expanded: showFilters() });
      }
      search.setQuery(`coverage:${key}`);
      search.setFilters({ source: "evidence", matchMode: "standard", includeDirs: key === "directory" });
      setShowFilters(false);
    });
    inputRef?.focus();
  }
  createEffect(() => {
    if (!search.query().startsWith("coverage:")) setBeforeCoverage(undefined);
  });
  async function exportAll() {
    const target = page();
    if (!target?.snapshot || !target.options || exporting() || !currentProject()) return;
    const session = props.sessionId;
    const current = () => currentProject() && props.sessionId === session;
    const { options, snapshot } = target;
    const containerPath = options.containerPath ?? (props.sources?.length === 1 ? props.sources[0] : undefined);
    let path: string | null = null;
    const record = (message: string, outcome: {status: "completed"; sha256: string} | {status: "failed"; error: string}) => {
      if (!current()) return;
      // The written export still belongs in this session's activity after a
      // query change, but its receipt does not describe the newly shown page.
      if (page() === target) setExportMessage(message);
      if (!projectId) return;
      try {
        props.onExportActivity?.("export", "search_export", message, containerPath, {
          projectId, sessionId: session, containerPath, query: options.query, snapshot, outputPath: path,
          ...(outcome.status === "completed" ? { totalHits: target.totalHits } : { expectedHits: target.totalHits }),
          ...outcome,
        });
      } catch (err) {
        if (page() === target) setExportMessage(message + " The project activity could not be recorded. " + String(err));
      }
    };
    setExporting(true);
    setExportMessage("");
    try {
      path = await save({ defaultPath: "evidence-search.jsonl", filters: [{ name: "JSON Lines", extensions: ["jsonl"] }] });
      if (!path || !current() || !props.isOpen || page() !== target) return;
      if (!projectId || !session) throw new Error("Open a project session to record the search export.");
      const receipt = await exportSearchResults(options, snapshot, path, { projectId, sessionId: session });
      if (receipt.path !== path || receipt.totalHits !== target.totalHits || !/^[a-f0-9]{64}$/.test(receipt.sha256))
        throw new Error("Export receipt does not match the displayed search.");
      const matches = receipt.totalHits === 1 ? "match" : "matches";
      record(`Saved ${receipt.totalHits} indexed ${matches} for “${options.query}” to ${receipt.path} · SHA-256 ${receipt.sha256}`,
        { status: "completed", sha256: receipt.sha256 });
    } catch (err) {
      record(`Search export failed. ${String(err)}`, { status: "failed", error: String(err) });
    } finally {
      setExporting(false);
    }
  }
  const previous: Position[] = [];
  let scopeKey = "";
  let restarted = false;
  function advance() {
    const current = page();
    if (!current?.nextCursor) return;
    previous.push(position());
    setPosition({ cursor: current.nextCursor, start: position().start + current.count });
  }
  createEffect(async () => {
    const id = ++request;
    const q = search.debouncedQuery();
    const waiting = waitingForIndex();
    const scope = JSON.stringify([q, search.filters(), retry(), sourceVersion()]);
    if (scopeKey !== scope || waiting) {
      scopeKey = scope;
      previous.length = 0;
      if (untrack(position).cursor) setPosition({ start: 0 });
    }
    if (props.isOpen && !waiting && q && q===resume?.query && resume.pages?.length && !missingScope()) {
      const pages = resume.pages;
      resume.pages = [];
      previous.push({start:0},...pages.slice(0,-1));
      setPosition(pages[pages.length-1]);
    }
    const current = position();
    const key = JSON.stringify([scope, current.cursor]);
    const unavailable = blocked();
    if (waiting || unavailable) cached = "";
    if (!props.isOpen) return;
    if (cached === key && search.query() === q) return;
    cached = "";
    scroll = 0;
    setChecked(new Set<string>());
    setQueryFailed(false);
    setCoverageWarning("");
    setExportMessage("");
    setPage(undefined);
    if (missingScope() || waiting || unavailable || !q.trim() || search.query() !== q) {
      setQueryFailed(!!unavailable && !!q.trim());
      search.setIsSearching(false);
      search.setResults([]);
      return;
    }

    search.setResults([]);
    setSelectedIndex(0);
    search.setIsSearching(true);
    try {
      const warnings: string[] = [];
      let evidence: EvidencePage | undefined;
      const results = await props.onSearch(q, search.filters(), message => warnings.push(message), {
        cursor: current.cursor,
        isCurrent: () => currentProject() && id === request,
        report: value => { evidence = value; },
      });
      if (!currentProject() || id !== request) return;
      setPage(evidence);
      if (restarted) warnings.push("Saved results changed. Search restarted on the first page.");
      restarted=false;
      setCoverageWarning(warnings.join(" "));
      cached = key;
      search.setResults(results);
      const saved = resume;
      resume = undefined;
      const index = saved?.resultId ? results.findIndex(r => r.id === saved.resultId) : -1;
      scroll = saved && (!saved.resultId || index >= 0) ? saved.scroll : 0;
      setSelectedIndex(Math.max(0,index));
      queueMicrotask(() => {
        if (currentProject() && id === request && resultsRef) resultsRef.scrollTop = scroll;
      });
      search.addToHistory(q);
    } catch (e) {
      if (!currentProject() || id !== request) return;
      if (current.cursor && resume && /cursor|index or filters changed/i.test(String(e))) {
        resume=undefined;
        previous.length=0;
        restarted=true;
        setPosition({start:0});
        return;
      }
      log.error("Search failed:", e);
      setQueryFailed(true);
      setCoverageWarning(String(e));
      search.setResults([]);
    } finally {
      if (currentProject() && id === request) search.setIsSearching(false);
    }
  });

  const moveSelection = (delta: number) => {
    const last = search.results().length - 1;
    if (last < 0) return;
    const next = Math.max(0, Math.min(last, selectedIndex() + delta));
    setSelectedIndex(next);
    resultsRef?.children[next]?.scrollIntoView?.({ block: "nearest" });
  };

  // Keyboard navigation
  const handleKeyDown = (e: KeyboardEvent) => {
    const results = search.results();
    
    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        moveSelection(1);
        break;
      case "ArrowUp":
        e.preventDefault();
        moveSelection(-1);
        break;
      case "Enter":
        e.preventDefault();
        if (results[selectedIndex()]) {
          props.onSelectResult(results[selectedIndex()]);
          props.onClose();
        }
        break;
      case "Escape":
        e.preventDefault();
        props.onClose();
        break;
    }
  };

  // Close on click outside
  onMount(() => {
    const handleClickOutside = (e: MouseEvent) => {
      const target = e.target as HTMLElement;
      if (props.isOpen && !target.closest(".search-panel")) {
        props.onClose();
      }
    };
    // makeEventListener auto-cleans up on component unmount
    makeEventListener(document, "mousedown", handleClickOutside);
  });

  return (
    <Show when={props.isOpen}>
      <div class="fixed inset-0 bg-black/60 backdrop-blur-sm z-50 flex items-start justify-center pt-16 animate-fade-in">
        <div class="search-panel w-[640px] max-w-[95vw] max-h-[75vh] flex flex-col bg-bg-panel border border-border rounded-2xl shadow-2xl overflow-hidden animate-slide-up"
          style={{ "box-shadow": "0 25px 50px -12px rgba(0, 0, 0, 0.5), 0 0 0 1px rgba(var(--color-accent-rgb), 0.1)" }}
          role="dialog" aria-modal="true" aria-label="Search files and content"
        >
          <div class="flex gap-2 flex-wrap items-center px-4 py-2 text-xs">
            <label>Search in <select class="bg-bg-secondary max-w-56" value={scope()} onChange={event => {
              const value = event.currentTarget.value;
              search.setFilters(prev => ({...prev,
                source: value === "records" ? "records" : value === "all" ? undefined : "evidence",
                containerPath: ["all","records","evidence"].includes(value) ? undefined : value }));
            }}>
              <Show when={missingScope()}><option value={search.filters().containerPath}>Unavailable · {search.filters().containerPath}</option></Show>
              <option value="all">Evidence and project records</option>
              <option value="records">Project records</option>
              <option value="evidence">All evidence</option>
              <For each={props.sources}>{path => <option value={path}>{path}</option>}</For>
            </select></label>
            <button class="text-accent" disabled={!search.query().trim()} onClick={() => search.saveSearch(search.query())}>Save search</button>
            <Show when={search.savedSearches().length}>
              <select aria-label="Saved searches" class="bg-bg-secondary max-w-32" onChange={e => {
                const saved = search.savedSearches().find(s => s.id === e.currentTarget.value);
                if (saved) search.loadSavedSearch(saved);
                e.currentTarget.value = "";
              }}>
                <option value="">Saved searches</option>
                <For each={search.savedSearches()}>{s => <option value={s.id}>{s.name}</option>}</For>
              </select>
            </Show>
            <button class="text-accent" onClick={() => setRetry(n => n+1)}>Refresh</button>
            <Show when={beforeCoverage()}>{previous => (
              <button class="text-accent" onClick={() => {
                const saved = previous();
                batch(() => {
                  search.setQuery(saved.query);
                  search.setFilters(saved.filters);
                  setShowFilters(saved.expanded);
                  setBeforeCoverage(undefined);
                });
                inputRef?.focus();
              }}>Restore search</button>
            )}</Show>
          </div>
          <Show when={missingScope()}><p role="alert" class="px-4 py-2 text-xs text-warning">Saved evidence source unavailable. Choose another search scope above.</p></Show>
          {/* Search Input */}
          <div class="flex items-center gap-2.5 px-4 py-3 border-b border-border/50 bg-bg-secondary/30">
            <div class="p-1.5 rounded-md bg-accent/10 text-accent">
              <HiOutlineMagnifyingGlass class="w-4 h-4" />
            </div>
            <input
              ref={inputRef}
              aria-label="Search evidence and project records"
              type="text"
              class="min-w-0 flex-1 bg-transparent border-none outline-none text-txt text-sm placeholder-txt-muted"
              placeholder={props.placeholder ?? "Search files and content..."}
              value={search.query()}
              onInput={(e) => search.setQuery(e.currentTarget.value)}
              onKeyDown={handleKeyDown}
              onFocus={() => setShowHistory(true)}
              onBlur={() => setTimeout(() => setShowHistory(false), 200)}
            />
            <Show when={search.isSearching()}>
              <CoreSpinner size={20} />
            </Show>
            <Show when={search.query().trim() && search.query() === search.debouncedQuery() && !missingScope() && !queryFailed() && !waitingForIndex() && !search.isSearching()}>
              <span class="text-xs text-txt-muted px-2 py-1 bg-bg-secondary rounded-md">
                {search.results().length} shown
              </span>
            </Show>
            <button
              class={`p-2 rounded-lg transition-colors ${showFilters() ? "bg-accent/15 text-accent" : "hover:bg-bg-hover text-txt-secondary"}`}
              disabled={search.filters().source === "records"}
              onClick={() => setShowFilters(!showFilters())}
              title="Toggle filters"
              aria-label="Toggle filters"
              aria-pressed={showFilters()}
            >
              <HiOutlineAdjustmentsHorizontal class="w-4 h-4" />
            </button>
            <button
              class="p-2 rounded-lg hover:bg-bg-hover text-txt-secondary transition-colors"
              onClick={props.onClose}
              title="Close (Esc)"
              aria-label="Close search"
            >
              <HiOutlineXMark class="w-4 h-4" />
            </button>
          </div>

          <Show when={usesEvidence() && props.searchIndex?.opening()}>
            <div class="px-4 py-2 text-xs text-txt-muted" role="status">Opening saved search index…</div>
          </Show>
          <Show when={usesEvidence() && props.searchIndex && !props.searchIndex.indexReady() && props.searchIndex.indexError()}>
            <div class="px-4 py-2 text-xs text-warning" role="status">{props.searchIndex?.indexError()}
              <IndexControls index={props.searchIndex!} />
            </div>
          </Show>
          <Show when={usesEvidence() && props.searchIndex?.indexReady() && !props.searchIndex.opening() && props.searchIndex}>
            {(index) => (
              <div class="flex flex-wrap items-center justify-between gap-3 px-4 py-2 border-b border-border text-xs text-txt-muted">
                <span role="status" class="break-words min-w-0 max-h-24 overflow-auto" classList={{ "text-warning": !!index().indexError() }}>
                  <Show when={!index().indexing() && index().indexError() && index().stats()?.contentIndexedDocs}>
                    <span class="block text-txt-muted">Files with indexed text · {index().stats()?.contentIndexedDocs.toLocaleString()}</span>
                  </Show>
                  {index().indexing()
                    ? (index().paused() ? "Indexing paused · " : "") + indexingLabel(index().indexProgress())
                    : index().indexError() || (index().stats()?.contentIndexedDocs
                      ? `Files with indexed text · ${index().stats()?.contentIndexedDocs.toLocaleString()}`
                      : contentRequested()
                        ? "No searchable text extracted. Review coverage below."
                        : "Search names now. Index contents to search inside supported files.")}
                  <Show when={index().indexing() && !index().stopping() && search.query().trim() && !missingScope()}>
                    <span class="block text-txt">Your search will run automatically when indexing finishes.</span>
                  </Show>
                  <Show when={isMac && index().indexing() && index().indexProgress()?.phase === "extractingContent"}>
                    <span class="block text-txt-muted">Local OCR can take up to three minutes to start. Pause and stop wait for active files to finish.</span>
                  </Show>
                </span>
                <IndexControls index={index()} />
                <Show when={!index().indexing() && !(index().indexError() && contentRequested())}>
                <button class="btn-sm whitespace-nowrap"
                  onClick={() => {
                    search.updateFilter("searchContent", true);
                    void index().rebuildIndex(true);
                  }}>
                  {contentRequested() ? "Rebuild content index" : "Index file contents"}
                </button>
                </Show>
              </div>
            )}
          </Show>

          <Show when={usesEvidence() && !waitingForIndex() && coverage()}>{(summary) => (
            <EvidenceCoverage coverage={summary()} onInspect={inspectCoverage} />
          )}</Show>
          <Show when={exportMessage()}>
            <div class="break-all select-text px-4 py-2 text-xs max-h-24 overflow-auto" role="status">{exportMessage()}</div>
          </Show>
          <Show when={page()}>{(info) => (
            <div class="flex items-center gap-2 px-4 py-2 text-xs" role="status">
              <span class="flex-1">
                Indexed evidence {info().count ? position().start + 1 : 0}–{position().start + info().count} of {info().totalHits}
              </span>
              <Show when={info().snapshot && info().options}>
                <button class="btn-sm" disabled={exporting()} onClick={exportAll}>
                  {exporting() ? "Exporting…" : "Export all evidence hits"}
                </button>
              </Show>
              <button class="btn-sm" disabled={!position().cursor} onClick={() => setPosition(previous.pop()!)}>
                Previous page
              </button>
              <button class="btn-sm" disabled={!info().nextCursor} onClick={advance}>Next page</button>
            </div>
          )}</Show>
          <Show when={coverageWarning()}>
            <div class="px-4 py-2 text-xs text-warning" role="status">{coverageWarning()}</div>
          </Show>

          {/* Filters */}
          <Show when={showFilters() && search.filters().source !== "records"}>
            <SearchFilters
              filters={search.filters}
              updateFilter={search.updateFilter}
              resetFilters={search.resetFilters}
            />
          </Show>

          {/* Search History (shown when input is focused and empty) */}
          <Show when={showHistory() && !search.query() && search.searchHistory().length > 0}>
            <SearchHistory
              history={search.searchHistory}
              setQuery={search.setQuery}
              clearHistory={search.clearHistory}
            />
          </Show>

          {/* Results */}
          <div ref={resultsRef} onScroll={e => { scroll = e.currentTarget.scrollTop; }} class="flex-1 overflow-y-auto">
            <RecognizedPages pages={pages} select={result => { props.onSelectResult(result); props.onClose(); }}/>
            <Show when={search.results().length > 0}>
              <For each={search.results()}>
                {(result, index) => (
                  <div class="flex items-center">
                    <Show when={props.onBookmarkResults && !result.isDir && !result.id.startsWith("fts:")}>
                      <input type="checkbox" class="ml-3" aria-label={"Select " + result.name} checked={checked().has(result.id)}
                        onChange={e => {
                          const next = new Set(checked());
                          if (e.currentTarget.checked) next.add(result.id); else next.delete(result.id);
                          setChecked(next);
                        }} />
                    </Show>
                  <SearchResultItem
                    result={result}
                    isSelected={selectedIndex() === index()}
                    onSelect={() => {
                      setSelectedIndex(index());
                      props.onSelectResult(result);
                      props.onClose();
                    }}
                    onMouseEnter={() => setSelectedIndex(index())}
                  />
                  </div>
                )}
              </For>
            </Show>

            {/* No results or empty states */}
            <Show when={queryFailed()}>
              <div class="flex items-center justify-center gap-3 py-12" role="alert">
                <span class="text-warning">Search could not finish.</span>
                <button class="btn-sm" onClick={() => setRetry(n => n + 1)}>Retry search</button>
              </div>
            </Show>
            <Show when={search.query() === search.debouncedQuery() && search.debouncedQuery() && !missingScope() && !queryFailed() && !waitingForIndex() && !search.isSearching() && search.results().length === 0 && !pages.pending() && !pages.result().length}>
              <SearchEmptyStates
                query={search.debouncedQuery()}
                limitedCoverage={!!coverageWarning() || limited()}
                showFilters={showFilters()}
                resetFilters={search.resetFilters}
              />
            </Show>

            <Show when={!search.query() && !showHistory()}>
              <SearchEmptyStates
                query=""
                showFilters={showFilters()}
                resetFilters={search.resetFilters}
              />
            </Show>
          </div>

          {/* Footer with result count */}
          <Show when={search.results().length > 0}>
            <div class="px-4 py-2.5 border-t border-border/50 bg-bg-secondary/30 flex items-center justify-between">
              <span class="text-xs text-txt-secondary">
                {selectedIndex() + 1} of {search.results().length} result{search.results().length !== 1 ? "s" : ""}
              </span>
              <button class="btn-sm" disabled={selectedIndex() === 0} onClick={() => moveSelection(-1)}>Previous</button>
              <button class="btn-sm" disabled={selectedIndex() >= search.results().length - 1} onClick={() => moveSelection(1)}>Next</button>
              <Show when={checked().size}><button class="btn-sm" onClick={() => {
                props.onBookmarkResults?.(search.results().filter(r => checked().has(r.id)), search.debouncedQuery());
                setChecked(new Set<string>());
              }}>Bookmark ({checked().size})</button></Show>
              <span class="text-xs text-txt-muted flex items-center gap-1.5">
                <HiOutlineClock class="w-3.5 h-3.5" />
                <Kbd keys={ModifierKeys.enter} muted /> to open
              </span>
            </div>
          </Show>
        </div>
      </div>
    </Show>
  );
}
