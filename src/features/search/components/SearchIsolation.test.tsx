import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, expect, it, vi } from "vitest";
import { save } from "@tauri-apps/plugin-dialog";
import { mockInvoke } from "@/__tests__/setup";
import type { SearchResume } from "@/features/projects/state/reviewWorkspace";
import { SearchPanel } from "./SearchPanelComponent";
import type { SearchPanelProps, SearchResult } from "../types";

const cleanup: (() => void)[] = [];
afterEach(() => {
  while (cleanup.length) cleanup.pop()!();
  vi.mocked(save).mockReset();
  localStorage.clear();
});

const hit = (name: string) => ({ name, id: name, path: "/" + name, isDir: false, size: 1, score: 1 });
const run: SearchPanelProps["onSearch"] = async (query, _filters, _warn, page) => {
  page?.report({ totalHits: 1, count: 1, snapshot: "snapshot", options: { query } });
  return [hit(query + ".txt")];
};

function panel(props: Partial<SearchPanelProps>) {
  const host = document.createElement("div");
  document.body.append(host);
  const select = vi.fn();
  const record = vi.fn();
  let capture!: () => SearchResume;
  const dispose = render(() => <SearchPanel isOpen onSearch={run} onClose={vi.fn()} onSelectResult={select}
    registerSearch={fn => { capture = fn; }} onExportActivity={record} onBookmarkResults={vi.fn()} {...props} />, host);
  const release = () => { dispose(); host.remove(); };
  cleanup.push(release);
  const input = () => host.querySelector<HTMLInputElement>('input[type="text"]')!;
  const type = (query: string) => {
    input().value = query;
    input().dispatchEvent(new Event("input", { bubbles: true }));
  };
  const button = (label: string) => Array.from(host.querySelectorAll("button")).find(b => b.textContent === label);
  const ready = () => vi.waitFor(() => expect(button("Export all evidence hits")).toBeDefined(), {timeout: 2500});
  return { host, release, type, input, button, ready, select, record, snapshot: () => capture() };
}

it("resets hits, selection, saved queries and page state on a direct project switch", async () => {
  const [owner, switchTo] = createSignal("one");
  const p = panel({ get projectKey() { return owner(); } });
  p.type("alpha");
  await p.ready();
  p.button("Save search")!.click();
  p.host.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
  expect(p.snapshot().saved?.items).toHaveLength(1);
  switchTo("two");
  p.input().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  expect(p.select).not.toHaveBeenCalled();
  expect(p.host.textContent).not.toContain("alpha");
  expect(p.button("Export all evidence hits")).toBeUndefined();
  expect(p.button("Bookmark (1)")).toBeUndefined();
  expect(p.snapshot()).toMatchObject({ query: "", saved: { projectId: "two", items: [] } });
});

it("discards late results instead of persisting history after owner disposal", async () => {
  let finish!: (results: SearchResult[]) => void;
  const pending = vi.fn(() => new Promise<SearchResult[]>(resolve => { finish = resolve; }));
  const p = panel({ projectKey: "one", onSearch: pending });
  p.type("late");
  await vi.waitFor(() => expect(pending).toHaveBeenCalledOnce());
  p.release();
  finish([hit("late.txt")]);
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(p.snapshot().resultId).toBeUndefined();
  expect(localStorage.length).toBe(0);
});

it("never reuses a query or a legacy ID-only save when opening a different copy", async () => {
  const [path, change] = createSignal("/A/one.cffx");
  localStorage.setItem("core-search-one", JSON.stringify({
    history: ["old history"],
    saved: [{ id: "legacy", query: "old", name: "old", createdAt: new Date(), filters: {} }],
  }));
  const p = panel({ projectKey: "one", sessionId: "session", get projectPath() { return path(); } });
  p.type("private");
  await p.ready();
  p.button("Save search")!.click();
  expect(p.snapshot().saved?.items).toHaveLength(1);
  change("/B/one.cffx");
  p.input().focus();
  expect(p.snapshot()).toMatchObject({ query: "", saved: { items: [] } });
  expect(p.host.textContent).not.toContain("private");
  expect(p.host.textContent).not.toContain("old history");
});

it("suppresses search between session close and database rebind", async () => {
  const [session, change] = createSignal<string | null>(null);
  const search = vi.fn(run);
  const p = panel({ projectKey: "one", initialQuery: "new", get sessionId() { return session(); }, onSearch: search });
  expect(p.input()).toBeNull();
  expect(search).not.toHaveBeenCalled();
  change("new");
  await p.ready();
  expect(search).toHaveBeenCalledOnce();
});

it("does not query an index that failed to detach or present a false zero-result search", async () => {
  const [blocked, setBlocked] = createSignal(true);
  const search = vi.fn(run);
  const index = {
    opening: () => false, indexing: () => false, indexReady: () => false, stats: () => null,
    queryBlocked: blocked, indexError: () => blocked() ? "Cannot close old index" : "",
    changing: () => false, indexProgress: () => null,
  } as unknown as SearchPanelProps["searchIndex"];
  const p = panel({ projectKey: "two", sessionId: "B", searchIndex: index, onSearch: search });
  p.type("blocked");
  await vi.waitFor(() => expect(p.host.textContent).toContain("Search could not finish"));
  expect(search).not.toHaveBeenCalled();
  expect(p.host.textContent).not.toContain("No results found");
  setBlocked(false);
  await p.ready();
  expect(search).toHaveBeenCalledOnce();
});

it("keeps recent and unsaved project queries private between sessions with the same project ID", async () => {
  const a = panel({ projectKey: "copy", sessionId: "examiner-A" });
  a.type("private-A");
  await a.ready();
  a.button("Save search")!.click();
  const b = panel({ projectKey: "copy", sessionId: "examiner-B" });
  b.input().focus();
  expect(b.snapshot().saved?.items).toEqual([]);
  expect(b.host.textContent).not.toContain("private-A");
  b.type("private-B");
  await b.ready();
  expect(b.host.textContent).toContain("private-B.txt");
  expect(a.host.textContent).toContain("private-A.txt");
  expect(a.host.textContent).not.toContain("private-B");
});

it("does not restore unowned profile history or saved searches in an unbound window", async () => {
  localStorage.setItem("ffx-search-history", JSON.stringify({ history: ["old-case"] }));
  const p = panel({});
  p.input().focus();
  expect(p.host.textContent).not.toContain("old-case");
  p.type("transient");
  await p.ready();
  expect(localStorage.getItem("ffx-search-history")).not.toContain("transient");
});

it("cancels a pending save dialog even when the same session value returns", async () => {
  const [owner, change] = createSignal("A");
  const p = panel({ projectKey: "one", get sessionId() { return owner(); } });
  p.type("first");
  await p.ready();
  let finish!: (value: string) => void;
  vi.mocked(save).mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  p.button("Export all evidence hits")!.click();
  change("B");
  change("A");
  finish("/exports/first.jsonl");
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(mockInvoke).not.toHaveBeenCalled();
  expect(p.record).not.toHaveBeenCalled();
});

it("does not dispatch an export after the displayed search changes during the save dialog", async () => {
  const p = panel({ projectKey: "one", sessionId: "same" });
  p.type("first");
  await p.ready();
  vi.mocked(save).mockImplementationOnce(async () => {
    p.type("second");
    return "/exports/first.jsonl";
  });
  p.button("Export all evidence hits")!.click();
  await p.ready();
  expect(p.host.textContent).toContain("second.txt");
  expect(mockInvoke).not.toHaveBeenCalled();
  expect(p.record).not.toHaveBeenCalled();
});

it("discards delayed export receipts after switching project and returning", async () => {
  const [owner, change] = createSignal("A");
  const p = panel({ sessionId: "A-session", get projectKey() { return owner(); } });
  p.type("first");
  await p.ready();
  const path = "/exports/result.jsonl";
  let finish!: () => void;
  vi.mocked(save).mockResolvedValueOnce(path);
  mockInvoke.mockImplementationOnce(() => new Promise(resolve => {
    finish = () => resolve({ path, totalHits: 1, sha256: "f".repeat(64) });
  }));
  p.button("Export all evidence hits")!.click();
  await vi.waitFor(() => expect(mockInvoke).toHaveBeenCalledOnce());
  change("B");
  change("A");
  finish();
  await new Promise(resolve => setTimeout(resolve, 0));
  expect(p.record).not.toHaveBeenCalled();
  expect(p.host.textContent).not.toContain(path);
});

it("records a dispatched export on its original query without putting its receipt on the next query", async () => {
  const p = panel({ projectKey: "same", sessionId: "same" });
  p.type("first");
  await p.ready();
  const path = "/exports/first.jsonl";
  let finish!: () => void;
  vi.mocked(save).mockResolvedValueOnce(path);
  mockInvoke.mockImplementationOnce(() => new Promise(resolve => {
    finish = () => resolve({ path, totalHits: 1, sha256: "f".repeat(64) });
  }));
  p.button("Export all evidence hits")!.click();
  await vi.waitFor(() => expect(mockInvoke).toHaveBeenCalledOnce());
  p.type("second");
  await vi.waitFor(() => expect(p.host.textContent).toContain("second.txt"));
  finish();
  await vi.waitFor(() => expect(p.record).toHaveBeenCalledOnce());
  expect(p.record.mock.calls[0][2]).toContain("Saved 1 indexed match for");
  expect(p.record.mock.calls[0][4]).toMatchObject({ status: "completed", query: "first", outputPath: path });
  expect(p.host.textContent).not.toContain(path);
});
