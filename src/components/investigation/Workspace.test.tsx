import {it,expect,vi} from "vitest";
import {render} from "solid-js/web";
import {FileReview,restoreFiles,layoutDefaults,Timeline,type ReviewFile} from "./Workspace";
import {ViewerContext,ViewerMemory,useDocumentPosition} from "./viewerMemory";
import type {ActivityLogEntry} from "../../types/project";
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
 const events=[{timestamp:"2026-01-02",description:"First",category:"hash",action:"verify"},{timestamp:"2026-01-03",description:"Second",category:"export",action:"report"}] as ActivityLogEntry[];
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
