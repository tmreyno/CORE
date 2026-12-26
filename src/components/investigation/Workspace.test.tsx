import {it,expect,vi} from "vitest";
import {render} from "solid-js/web";
import {createSignal, Show} from "solid-js";
import {FileReview,restoreFiles,layoutDefaults,Timeline,timelineEntry,type ReviewFile} from "./Workspace";
import {ViewerContext,ViewerMemory,useDocumentPosition} from "./viewerMemory";
import type {ActivityLogEntry} from "../../types/project";
it("resolves timeline links from entry views and review decisions without guessing the source", () => {
  const files: ReviewFile[] = ["first", "second"].map(containerPath => ({
    source: containerPath,
    status: "Reviewed",
    at: "2026-01-01",
    entry: { containerPath, entryPath: "docs/name", size: 23, name: "name", isDir: false, itemAddr: 542 },
  }));
  const view = { file_path: "docs/name", details: { containerPath: "second" } };
  const decision = { file_path: "second::docs/name" };
  expect(timelineEntry(view, files)).toBe(files[1].entry);
  expect(timelineEntry(decision, files)).toBe(files[1].entry);
  expect(timelineEntry({ file_path: view.file_path }, files)).toBeUndefined();
  expect(timelineEntry({ ...view, details: { containerPath: "missing" } }, files)).toBeUndefined();
  files.push({ ...files[1], entry: { ...files[1].entry, itemAddr: 1500 } });
  expect(timelineEntry(view, files)).toBeUndefined();
  expect(timelineEntry(decision, files)).toBeUndefined();
  expect(timelineEntry({ ...view, details: { ...view.details, itemAddr: 1500 } }, files)).toBe(files[2].entry);
  expect(timelineEntry({ ...decision, details: { ...view.details, itemAddr: 1500 } }, files)).toBe(files[2].entry);
  expect(timelineEntry({ ...decision, details: { itemAddr: 542 } }, files)).toBe(files[1].entry);
});
it("keeps identical filenames in distinct sources separate and reopens the right decision",()=>{
 const files:ReviewFile[]=["a","b"].map((source,i)=>({source,at:"2026-01-01",status:i?"Relevant":"Excluded",entry:{containerPath:source,entryPath:"docs/name",size:23,name:"name",isDir:false}}));
 const restored=restoreFiles(JSON.parse(JSON.stringify(files)));
 expect(restored.size).toBe(2);
 const host=document.createElement("div"),open=vi.fn();document.body.append(host);
 const dispose=render(()=><FileReview files={[...restored.values()]} open={open}/>,host);
 try{
  const buttons=()=>Array.from(host.querySelectorAll("button"));
  buttons().find(b=>b.textContent?.startsWith("Relevant"))!.click();
  buttons().find(b=>b.textContent?.startsWith("name"))!.click();
  expect(open).toHaveBeenCalledWith(files[1].entry);
  expect(layoutDefaults("Examine").hideLeft).toBe(true);
  expect(layoutDefaults("Browse").hideLeft).toBe(false);
 }finally{dispose();host.remove();}
});
it("shows latest decisions first, filters by event group and keeps the full history intact",()=>{
 const events=[{timestamp:"2026-01-02T00:00:00Z",description:"First",category:"hash",action:"verify"},{timestamp:"2026-01-03T00:00:00Z",description:"Second",category:"export",action:"report"}] as ActivityLogEntry[];
 const host=document.createElement("div");
 const dispose=render(()=><Timeline events={events} open={vi.fn()} canOpen={()=>false}/>,host);
 try{
 expect(host.querySelector("article")?.textContent).toContain("Second");
 const select=host.querySelector("select")!;
 select.value="Verification";select.dispatchEvent(new Event("change",{bubbles:true}));
 expect(host.textContent).toContain("First");expect(host.textContent).not.toContain("Second");
 expect(events[0].description).toBe("First");
 }finally{dispose();host.remove();}
});
it("attaches to a document viewport mounted after content is ready", async () => {
  const memory = new ViewerMemory(vi.fn());
  memory.restore([["doc", { top: 340 }]]);
  const [visible, setVisible] = createSignal(false);
  const host = document.createElement("div");
  document.body.append(host);
  function Doc() {
    const ref = useDocumentPosition(() => "doc", () => true);
    return <Show when={visible()}><div ref={ref} /></Show>;
  }
  const dispose = render(() => <ViewerContext.Provider value={memory}><Doc /></ViewerContext.Provider>, host);
  try {
    setVisible(true);
    await vi.waitFor(() => expect(host.firstElementChild?.scrollTop).toBe(340));
  } finally {
    dispose();
    host.remove();
  }
});
it("round trips document scrolling through a fresh viewer memory",async()=>{
 const memory=new ViewerMemory(vi.fn());
 memory.restore([["one",{top:240,left:52,zoom:1.5}]]);
 const host=document.createElement("div");document.body.appendChild(host);
 function Doc(){const ref=useDocumentPosition(()=>"one",()=>true);return <div ref={ref}/>;}
 const dispose=render(()=><ViewerContext.Provider value={memory}><Doc/></ViewerContext.Provider>,host);
 try{
 const doc=host.firstElementChild!;
 await vi.waitFor(()=>expect(doc.scrollTop).toBe(240));
 doc.scrollTop=380;doc.dispatchEvent(new Event("scroll"));
 const next=new ViewerMemory(vi.fn());next.restore(JSON.parse(JSON.stringify(memory.snapshot())));
 expect(next.get("one")?.top).toBe(380);
 }finally{dispose();host.remove();}
});

it("orders evidence at its source precision and leaves unresolved timestamps last", () => {
  const events: ActivityLogEntry[] = [
    "2026-02-30T01:00:00Z",
    "2026-01-02T01:00:00.0000001+01:00",
    "2026-01-02T00:00:00.0000002Z",
    "2026-01-02T00:00:00",
  ].map((timestamp, i) => ({
    id: String(i), timestamp, category: "file", action: "evidence_event",
    user: "Evidence", description: "Item " + i,
  }));
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <Timeline events={events} open={vi.fn()} canOpen={() => false}/>, host);
  const rows = () => Array.from(host.querySelectorAll("article"), e => e.textContent?.match(/Item (\d)/)?.[1]);
  try {
    expect(rows()).toEqual(["2", "1", "0", "3"]);
    expect(host.textContent).toContain("Unresolved time");
    host.querySelector("button")!.click();
    expect(rows()).toEqual(["1", "2", "0", "3"]);
  } finally {
    dispose();
    host.remove();
  }
});
