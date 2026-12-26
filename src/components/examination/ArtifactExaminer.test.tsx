import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { createSignal } from "solid-js";
import { mockInvoke } from "../../__tests__/setup";
import { isArtifactName, type ArtifactRecord, type ArtifactView } from "../../api/artifactExamination";
import ArtifactExaminer from "./ArtifactExaminer";
import { visibleRecords } from "./artifactReview";

const entry = {
  containerPath:"/case/image.ad1",entryPath:"logs/System.evtx",name:"System.evtx",size:4096,dataAddr:42,isDir:false,
};
const early="2020-01-01T00:00:00.000000100Z";
const late="2020-01-01T00:00:00.000000200Z";
const other="2020-01-01T00:00:01.000000000Z";
const one:ArtifactRecord={
  id:"evtx-4-0",title:"Event Alpha",summary:"Record 4",fields:[["Source","First"]],
  times:[["Event created",early],["Record written",other]],truncated:false,
};
const two:ArtifactRecord={
  id:"evtx-5-1",title:"Event Beta",summary:"Record 5",
  fields:[...Array.from({length:7},(_,i):[string,string]=>["Field",String(i)]),["Data","<img onerror=fail> advapi32.dll"]],
  times:[["Event created",late],["Record written",late]],truncated:false,
};
const untimed:ArtifactRecord={...one,id:"untimed",title:"Reference",summary:"File path",times:[]};
const data:ArtifactView={format:"Windows event log",notes:["Test records"],skipped:0,truncated:false,records:[one,two,untimed]};
let dispose:()=>void;
const host=document.createElement("div");
beforeEach(()=>{document.body.appendChild(host);mockInvoke.mockReset();});
afterEach(()=>{dispose?.();host.remove();});
function button(name:string){
  const el=Array.from(host.querySelectorAll("button")).find(b=>b.textContent?.trim()===name||b.getAttribute("aria-label")===name);
  expect(el,name).toBeDefined();
  return el!;
}
function change(label:string,value:string){
  const el=host.querySelector<HTMLSelectElement|HTMLInputElement>(`[aria-label="${label}"]`)!;
  el.value=value;
  el.dispatchEvent(new Event(el.tagName==="SELECT"?"change":"input",{bubbles:true}));
}
const selected=()=>host.querySelector('[aria-label="Selected artifact record"]');
async function open(query="",initialId?:string,view=data){
  mockInvoke.mockResolvedValueOnce(view);
  const bookmark=vi.fn(),timeline=vi.fn();
  dispose=render(()=><ArtifactExaminer entry={entry} query={query} initialId={initialId} onBookmark={bookmark} onTimeline={timeline}/>,host);
  await vi.waitFor(()=>expect(host.textContent).toContain(view.format));
  return {bookmark,timeline};
}
it("offers artifact records for browser stores, SQLite candidates and Windows artifacts",()=>{
  for(const name of ["project.db","other.sqlite","messages.SQLITE3","History","places.sqlite","History.db","X.PF","WINDOWS.LNK","test.EVTX","x.customDestinations-ms","x.automaticDestinations-ms"]) expect(isArtifactName(name)).toBe(true);
  for(const name of ["trace.pf.txt","History-journal"]) expect(isArtifactName(name)).toBe(false);
});
it("orders exact instants, leaves undated rows last and honors the chosen clock",()=>{
  expect(visibleRecords([untimed,one,two],"","newest","")).toEqual([two,one,untimed]);
  expect(visibleRecords([two,untimed,one],"","oldest","")).toEqual([one,two,untimed]);
  expect(visibleRecords(data.records,"","newest","Record written")).toEqual([one,two,untimed]);
});
it("passes the AD1 data address and retains a late matching field in bookmarks",async()=>{
  const {bookmark}=await open('content:"advapi32"');
  expect(mockInvoke).toHaveBeenCalledWith("examine_artifact",{containerPath:entry.containerPath,entryPath:entry.entryPath,size:entry.size,dataAddr:42});
  expect(selected()?.querySelector("mark")?.textContent).toBe("advapi32");
  expect(selected()?.querySelector("img")).toBeNull();
  expect(host.textContent).toContain("1 of 3 records");
  button("Bookmark record").click();
  expect(bookmark.mock.calls[0][0]).toMatchObject({kind:"artifact",id:two.id,timestamp:late,description:expect.stringContaining("advapi32.dll")});
});
it("selects a different timestamp for the same record and restores its exact location",async()=>{
  const {timeline,bookmark}=await open("advapi32",one.id+"@1");
  expect(selected()?.textContent).toContain("Event Alpha");
  button("Add to timeline").click();
  expect(timeline.mock.calls[0][0]).toMatchObject({id:one.id+"@1",title:"Record written · Event Alpha",timestamp:other,description:expect.stringContaining("Record written")});
  selected()?.querySelector<HTMLInputElement>('input[type=radio]')!.click();
  button("Bookmark record").click();
  expect(bookmark.mock.calls[0][0]).toMatchObject({id:one.id,timestamp:early,description:expect.stringContaining("Event created")});
});
it("supports filtering, sorting and reading an untimed row without fabricating a date",async()=>{
  const {timeline}=await open();
  expect(selected()?.textContent).toContain("Event Beta");
  change("Sort artifact records","oldest");
  expect(selected()?.textContent).toContain("Event Alpha");
  change("Filter artifact records","Reference");
  expect(button("Add to timeline").disabled).toBe(true);
  button("Add to timeline").click();
  expect(timeline).not.toHaveBeenCalled();
  change("Filter artifact records","no result here");
  expect(selected()).toBeNull();
  button("Clear filter").click();
  expect(selected()?.textContent).toContain("Event Alpha");
});
it("limits rendered rows, reports omissions and paginates to a restored record",async()=>{
  const records=Array.from({length:80},(_,n)=>({...one,id:String(n),title:"Record "+n}));
  await open("","78",{...data,records,truncated:true,skipped:3});
  expect(host.querySelectorAll("button[aria-pressed]").length).toBe(30);
  expect(selected()?.textContent).toContain("Record 78");
  expect(host.textContent).toContain("Partial sample");
  expect(host.textContent).toContain("3 errors");
  button("Previous records").click();
  expect(host.querySelectorAll("button[aria-pressed]").length).toBe(50);
  button("Next records").click();
  expect(selected()?.textContent).toContain("Record 50");
});
it("discards stale loads and presents an actionable retry after evidence read failure",async()=>{
  let finish!:(result:ArtifactView)=>void;
  const pending=new Promise<ArtifactView>(resolve=>{finish=resolve;});
  mockInvoke.mockReturnValueOnce(pending).mockRejectedValueOnce("Segment missing").mockResolvedValueOnce(data);
  const [source,setSource]=createSignal(entry);
  dispose=render(()=><ArtifactExaminer entry={source()} onBookmark={vi.fn()}/>,host);
  setSource({...entry,entryPath:"new.evtx"});
  await vi.waitFor(()=>expect(host.textContent).toContain("Segment missing"));
  finish({...data,format:"Wrong source"});
  await pending;
  expect(host.textContent).not.toContain("Wrong source");
  button("Retry").click();
  await vi.waitFor(()=>expect(selected()?.textContent).toContain("Event Beta"));
});

it.each(["missing-record", one.id + "@8"])("does not substitute another record or time for %s", async id => {
  const { timeline } = await open("", id);
  expect(host.textContent).toContain("saved record or timestamp is unavailable");
  expect(selected()).toBeNull();
  expect(host.querySelector('[aria-pressed="true"]')).toBeNull();
  host.querySelector<HTMLButtonElement>("button[aria-pressed]")!.click();
  expect(host.textContent).not.toContain("saved record or timestamp is unavailable");
  button("Add to timeline").click();
  expect(timeline).toHaveBeenCalledWith(expect.objectContaining({ id: two.id, timestamp: late }));
});
