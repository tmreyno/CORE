import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { expect, it, vi } from "vitest";
import { save } from "@tauri-apps/plugin-dialog";
import { mockInvoke } from "@/__tests__/setup";
import { readWorkspace, type SearchResume } from "@/features/projects/state/reviewWorkspace";
import { pageTerm } from "./RecognizedPages";
import { SearchPanel } from "./SearchPanelComponent";
import { SearchResultItem } from "./SearchResultItem";
import type { SearchPanelProps } from "../types";

it("persists an explicit save with its exact scope after a profile change and isolates other cases", () => {
  const host = document.createElement("div");
  document.body.append(host);
  const changed = vi.fn();
  const query = '  "Pattern" AND sensitive  ';
  const filters = {
    containerPath: "/case/A.E01", source: "evidence" as const, fileTypes: ["txt", "csv"],
    matchMode: "wholeWord" as const, caseSensitive: true, contentOnly: true, includeDirs: false,
    sizeRange: { min: 10, max: 16384 }, searchContent: true, includeHidden: true, useRegex: false,
  };
  let capture!: () => SearchResume;
  const mount = (key: string, resume: SearchResume) => render(() =>
    <SearchPanel isOpen projectKey={key} resumeSearch={resume} sources={[filters.containerPath]}
      registerSearch={get => { capture = get; }} onSearchChange={changed}
      onClose={vi.fn()} onSearch={vi.fn().mockResolvedValue([])} onSelectResult={vi.fn()} />, host);
  const menu = () => host.querySelector<HTMLSelectElement>("select[aria-label='Saved searches']");
  let dispose = mount("project-one", { query, filters, expanded: false, scroll: 0 });
  try {
    expect(capture().saved?.items).toHaveLength(0);
    Array.from(host.querySelectorAll("button")).find(b => b.textContent === "Save search")!.click();
    expect(changed).toHaveBeenCalledWith("saved");
    expect(menu()?.options).toHaveLength(2);
    const snapshot = { ...capture(), query: "later", filters: {} };
    const ui = JSON.parse(JSON.stringify({ review_workspace: { version: 1, search: snapshot } }));
    const resume = readWorkspace(ui)!.search!;
    expect(resume.saved?.items).toEqual([expect.objectContaining({ query, filters })]);
    dispose();
    localStorage.removeItem("core-search-project-one");
    dispose = mount("project-one", resume);
    const select = menu()!;
    select.selectedIndex = 1;
    select.dispatchEvent(new Event("change", { bubbles: true }));
    expect(capture()).toMatchObject({ query, filters });
    dispose();
    dispose = mount("project-two", resume);
    expect(menu()).toBeNull();
    expect(capture().query).toBe("");
    expect(capture().saved).toEqual({ projectId: "project-two", items: [] });
  } finally {
    dispose();
    host.remove();
    localStorage.removeItem("core-search-project-one");
    localStorage.removeItem("core-search-project-two");
  }
});

it("uses only case-scoped legacy searches when the portable list is absent", () => {
  const host = document.createElement("div");
  const item = { id: "legacy", name: "Subject", query: "subject", filters: { source: "records" }, createdAt: new Date() };
  const key = "core-search-legacy";
  localStorage.setItem(key, JSON.stringify({ saved: [item] }));
  let capture!: () => SearchResume;
  const mount = (saved?: SearchResume["saved"]) => render(() =>
    <SearchPanel isOpen projectKey="legacy" resumeSearch={{query:"",filters:{},expanded:false,scroll:0,saved}}
      registerSearch={get => { capture = get; }} onClose={vi.fn()} onSearch={vi.fn()} onSelectResult={vi.fn()} />, host);
  let dispose = mount();
  try {
    expect(capture().saved).toEqual({ projectId: "legacy", items: [item] });
    dispose();
    dispose = mount({ projectId: "legacy", items: [] });
    expect(capture().saved?.items).toHaveLength(0);
  } finally { dispose(); localStorage.removeItem(key); }
});

it("logs only confirmed search exports and distinct failures in the owning session", async () => {
  const host = document.createElement("div");
  document.body.append(host);
  const record = vi.fn();
  const [session, changeSession] = createSignal("session-A");
  const path = "/exports/test.jsonl";
  const sha256 = "3".repeat(64);
  const containerPath = "/image.E01";
  const run: SearchPanelProps["onSearch"] = async (query, _filters, _warn, page) => {
    page?.report({ totalHits: 3, count: 1, options: { query, containerPath }, snapshot: "snapshot-1" });
    return [{ id: "one", name: "one", path: "/one", size: 1, isDir: false, score: 1 }];
  };
  const dispose = render(() => <SearchPanel isOpen initialQuery="term" projectKey="export-owner"
    sessionId={session()} onExportActivity={record} onClose={vi.fn()} onSelectResult={vi.fn()} onSearch={run}/>, host);
  const button = () => Array.from(host.querySelectorAll("button")).find(b => b.textContent === "Export all evidence hits")!;
  try {
    await vi.waitFor(() => expect(button()).toBeDefined());
    vi.mocked(save).mockResolvedValueOnce(null);
    button().click();
    await vi.waitFor(() => expect(button()?.disabled).toBe(false));
    expect(record).not.toHaveBeenCalled();
    vi.mocked(save).mockResolvedValue(path);
    mockInvoke.mockResolvedValueOnce({ path, sha256, totalHits: 3 });
    button().click();
    await vi.waitFor(() => expect(record).toHaveBeenCalledTimes(1));
    expect(record).toHaveBeenLastCalledWith("export", "search_export", expect.any(String), containerPath, {
      status: "completed", totalHits: 3, sha256, outputPath: path, containerPath, query: "term",
      snapshot: "snapshot-1", projectId: "export-owner", sessionId: "session-A",
    });
    mockInvoke.mockResolvedValueOnce({ path, sha256, totalHits: 2 });
    button().click();
    await vi.waitFor(() => expect(record).toHaveBeenCalledTimes(2));
    expect(record.mock.calls[1][4]).toMatchObject({ status: "failed", expectedHits: 3 });
    expect(record.mock.calls[1][4]).not.toHaveProperty("sha256");
    mockInvoke.mockRejectedValueOnce(new Error("write failed"));
    button().click();
    await vi.waitFor(() => expect(record).toHaveBeenCalledTimes(3));
    expect(record.mock.calls[2][4]).toMatchObject({ status: "failed", error: "Error: write failed" });
    mockInvoke.mockImplementationOnce(async () => {
      changeSession("session-B");
      return { path, sha256, totalHits: 3 };
    });
    button().click();
    await vi.waitFor(() => expect(button()?.disabled).toBe(false));
    expect(mockInvoke).toHaveBeenCalledTimes(4);
    expect(record).toHaveBeenCalledTimes(3);
  } finally {
    dispose();
    host.remove();
    vi.mocked(save).mockReset();
    localStorage.removeItem("core-search-export-owner");
  }
});

it("keeps bookmark text literal while displaying full-text search highlights", () => {
  const host = document.createElement("div");
  const dispose = render(() => (
    <SearchResultItem
      result={{
        id: "fts:bookmarks:1", path: "Letters.ad1::Arrival.txt", name: "Arrival.txt",
        matchType: "bookmarks", size: 0, isDir: false, score: 1,
        matchContext: "Arrival.txt · <em>Gate</em> · Search “<mark>Z942</mark>”",
      }}
      isSelected={false} onSelect={vi.fn()} onMouseEnter={vi.fn()}
    />
  ), host);
  try {
    expect(host.textContent).toContain("Arrival.txt · <em>Gate</em> · Search “Z942”");
    expect(host.querySelector("mark")?.textContent).toBe("Z942");
    expect(host.querySelector("em")).toBeNull();
  } finally {
    dispose();
  }
});

it("distinguishes a failed search, a partial index and a completed search after restoration", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const [warning, setWarning] = createSignal("Partial index. Disk 01 — could not read content for 1 entry (Wishes 5.png)");
  const [indexing, setIndexing] = createSignal(false);
  const index = {
    opening: () => false, indexReady: () => true, indexing, indexProgress: () => null,
    paused: () => false, stopping: () => false, changing: () => false, controlError: () => "", control: vi.fn(),
    retry: vi.fn(() => setIndexing(true)),
    indexError: warning, stats: () => ({ contentIndexedDocs: 24 }),
    rebuildIndex: vi.fn(() => setIndexing(true)),
  } as unknown as SearchPanelProps["searchIndex"];
  const search = vi.fn().mockRejectedValueOnce(new Error("read failed")).mockResolvedValue([]);
  const dispose = render(() => <SearchPanel isOpen onClose={vi.fn()} onSelectResult={vi.fn()}
    searchIndex={index} initialQuery="workspace" onSearch={search} />, host);
  const button = (label: string) => Array.from(host.querySelectorAll("button")).find(b => b.textContent === label)!;
  try {
    await vi.waitFor(() => expect(host.textContent).toContain("Retry search"), { timeout: 3000 });
    expect(host.textContent).not.toContain("No results found");
    button("Retry search").click();
    await vi.waitFor(() => expect(host.textContent).toContain("Search coverage was limited"));
    expect(host.textContent).toContain("Wishes 5.png");
    expect(host.textContent).toContain("Files with indexed text · 24");
    expect(host.textContent).not.toContain("Rebuild content index");
    button("Retry indexing").click();
    expect(index!.retry).toHaveBeenCalledOnce();
    expect(host.textContent).toContain("Updating search index");
    expect(host.textContent).toContain("Your search will run automatically");
    expect(host.textContent).not.toContain("No results found");
    const searchesBeforeFinish = search.mock.calls.length;
    button("Pause indexing").click();
    expect(index!.control).toHaveBeenCalledWith("pause");
    button("Stop indexing").click();
    expect(index!.control).toHaveBeenCalledWith("cancel");
    setWarning("");
    setIndexing(false);
    await vi.waitFor(() => expect(host.textContent).toContain("No results found"));
    expect(host.textContent).not.toContain("Your search will run automatically");
    expect(search).toHaveBeenCalledTimes(searchesBeforeFinish + 1);
    expect(host.textContent).not.toContain("Wishes 5.png");
    expect(host.textContent).not.toContain("Retry indexing");
    button("Rebuild content index").click();
    expect(index!.rebuildIndex).toHaveBeenCalledWith(true);
  } finally {
    dispose();
    host.remove();
  }
});

it("opens the selected hit and never opens the previous query during debounce", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const select = vi.fn();
  const hits = ["alpha", "beta"].map(name => ({ id:name, name, path:"/"+name, size:4, isDir:false, score:1 }));
  const dispose = render(() => <SearchPanel isOpen onClose={vi.fn()} onSelectResult={select}
    initialQuery="old" onSearch={async q => q === "old" ? hits : [hits[1]]} />, host);
  try {
    const input = host.querySelector("input")!;
    const key = (key: string) => input.dispatchEvent(new KeyboardEvent("keydown", {key,bubbles:true}));
    await vi.waitFor(() => expect(host.textContent).toContain("1 of 2 results"));
    key("ArrowDown");
    expect(host.textContent).toContain("2 of 2 results");
    input.value = "new";
    input.dispatchEvent(new Event("input",{bubbles:true}));
    key("Enter");
    expect(select).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(host.textContent).toContain("1 of 1 result"));
    key("Enter");
    expect(select).toHaveBeenCalledWith(hits[1]);
  } finally { dispose(); host.remove(); }
});

it("retains the tenth hit, source filter and scroll offset across review", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const [open, setOpen] = createSignal(true);
  const select = vi.fn();
  const hits = Array.from({length:15}, (_,i) => ({
    id:String(i), path:"/hit"+i, name:"hit"+i, size:4, isDir:false, score:1, containerPath:"/lab/image.ad1",
  }));
  const run = vi.fn(async () => hits);
  const dispose = render(() => <SearchPanel isOpen={open()} onClose={() => setOpen(false)}
    projectKey="review" sources={["/lab/image.ad1"]} onSelectResult={select}
    initialQuery="hit" onSearch={run} />, host);
  try {
    const scope = host.querySelector("select")!;
    scope.value = "/lab/image.ad1";
    scope.dispatchEvent(new Event("change",{bubbles:true}));
    await vi.waitFor(() => expect(host.textContent).toContain("1 of 15 results"));
    const key = (key:string) => host.querySelector("input")!.dispatchEvent(new KeyboardEvent("keydown",{key,bubbles:true}));
    for (let i=0;i<9;i++) key("ArrowDown");
    const list = host.querySelector(".overflow-y-auto")!;
    list.scrollTop = 240;
    list.dispatchEvent(new Event("scroll"));
    key("Enter");
    expect(select).toHaveBeenCalledWith(hits[9]);
    expect(open()).toBe(false);
    setOpen(true);
    await Promise.resolve();
    expect(host.textContent).toContain("10 of 15 results");
    expect(host.querySelector("select")!.value).toBe("/lab/image.ad1");
    expect(host.querySelector(".overflow-y-auto")!.scrollTop).toBe(240);
    expect(run).toHaveBeenCalledOnce();
  } finally {dispose();host.remove();}
});

it("pages indexed evidence separately and resets the cursor on a new query", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const run: SearchPanelProps["onSearch"] = async (q, _filters, _warn, page) => {
    const last = !!page?.cursor;
    page?.report({ totalHits: 2, count: 1, nextCursor: last ? null : "next" });
    const name = q + (last ? "-second" : "-first");
    return [{ id: name, name, path: "/" + name, size: 4, isDir: false, score: 1 }];
  };
  const dispose = render(() => <SearchPanel isOpen onClose={vi.fn()} onSelectResult={vi.fn()}
    initialQuery="match" onSearch={run} />, host);
  const button = (label: string) => Array.from(host.querySelectorAll("button")).find(b => b.textContent?.trim() === label)!;
  try {
    await vi.waitFor(() => expect(host.textContent).toContain("1–1 of 2"));
    expect(button("Previous page").disabled).toBe(true);
    button("Next page").click();
    await vi.waitFor(() => expect(host.textContent).toContain("match-second"));
    expect(button("Next page").disabled).toBe(true);
    expect(host.textContent).toContain("2–2 of 2");
    button("Previous page").click();
    await vi.waitFor(() => expect(host.textContent).toContain("match-first"));
    button("Next page").click();
    await vi.waitFor(() => expect(host.textContent).toContain("match-second"));
    const input = host.querySelector("input")!;
    input.value = "fresh";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await vi.waitFor(() => expect(host.textContent).toContain("fresh-first"));
  } finally { dispose(); host.remove(); }
});

it("resumes a later search page and selects the same result by identity after reopening", async()=>{
 const host=document.createElement("div");document.body.append(host);
 const select=vi.fn();
 const run=vi.fn<SearchPanelProps["onSearch"]>(async()=>["one","two"].map(id=>({id,name:id,path:id,size:2,isDir:false,score:1})));
 const dispose=render(()=><SearchPanel isOpen sources={["/file.ad1"]} onClose={vi.fn()} onSearch={run} onSelectResult={select}
   resumeSearch={{query:"report",filters:{containerPath:"/file.ad1",caseSensitive:true},expanded:true,scroll:125,resultId:"two",pages:[{cursor:"after-one",start:25}]}}/>,host);
 try{
   await vi.waitFor(()=>expect(host.textContent).toContain("two"),{timeout:3000});
   expect(run.mock.calls[run.mock.calls.length-1]?.[3]?.cursor).toBe("after-one");
   expect(run.mock.calls[run.mock.calls.length-1]?.[1]).toMatchObject({caseSensitive:true,containerPath:"/file.ad1"});
   expect(host.querySelector(".overflow-y-auto")?.scrollTop).toBe(125);
   host.querySelector("input")!.dispatchEvent(new KeyboardEvent("keydown",{key:"Enter",bubbles:true}));
   expect(select).toHaveBeenCalledWith(expect.objectContaining({id:"two"}));
 }finally{dispose();host.remove();}
});

it("keeps a missing saved source scoped until another is chosen",async()=>{
 const host=document.createElement("div");document.body.append(host);
 const run=vi.fn().mockResolvedValue([]);
 const dispose=render(()=><SearchPanel isOpen sources={["/other"]} onClose={vi.fn()} onSearch={run} onSelectResult={vi.fn()}
   resumeSearch={{query:"report",filters:{containerPath:"/lost"},expanded:false,scroll:0}}/>,host);
 try{
   expect(host.textContent).toContain("Saved evidence source unavailable");
   const scope=host.querySelector("select")!;
   scope.value="/other";scope.dispatchEvent(new Event("change",{bubbles:true}));
   await vi.waitFor(()=>expect(run).toHaveBeenCalledOnce());
   expect(run.mock.calls[0][1].containerPath).toBe("/other");
 }finally{dispose();host.remove();}
});

it("keeps operators and punctuation literal for recognized-page phrase and substring searches", () => {
  expect(pageTerm("Research AND development", { matchMode: "phrase" })).toBe("Research AND development");
  expect(pageTerm("content:(A+B)?", { matchMode: "substring" })).toBe("content:(A+B)?");
  expect(pageTerm("red OR blue", { matchMode: "standard" })).toBe("");
  expect(pageTerm("red", { matchMode: "substring", source: "records" })).toBe("");
  expect(pageTerm("red", { matchMode: "phrase", fileTypes: [".doc"] })).toBe("");
});
