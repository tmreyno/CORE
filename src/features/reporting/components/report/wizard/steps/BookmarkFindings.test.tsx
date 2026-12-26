import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { expect, it, vi } from "vitest";
import { BookmarkFindings } from "./BookmarkFindings";
import { bookmarkFinding } from "../utils/bookmarkFinding";
import { BookmarkEditDialog } from "@/features/bookmarks/components/bookmarks/BookmarkEditDialog";
import { ViewerHeader } from "@/features/viewers/components/container-viewer/ViewerHeader";
import type { ProjectBookmark } from "@/types/project";
import type { Finding } from "../../types";

const { wizard } = vi.hoisted(() => ({ wizard: vi.fn() }));
vi.mock("../WizardContext", () => ({ useWizard: wizard }));

it("preserves search provenance without claiming that a coverage filter matched content", () => {
  const bookmark: ProjectBookmark = {
    id: "scan", target_type: "file", target_path: "test.ad1::scan.pdf", name: "scan.pdf",
    created_at: "2026-01-03", created_by: "Examiner", notes: "  Page 2. ",
  };
  const context = { searchQuery: "Pipelining", coverage: "ocr", matchType: "content" };
  expect(bookmarkFinding({ ...bookmark, context }).description).toContain("Page 2. Saved from the search “Pipelining”. OCR text matched.");
  expect(bookmarkFinding({ ...bookmark, context: { ...context, matchType: "preview", searchQuery: "coverage:ocr" } }).description)
    .toBe("Page 2. Saved from the search “coverage:ocr”.");
  expect(bookmarkFinding(bookmark).description).toBe("Page 2.");
  expect(bookmarkFinding({ ...bookmark, notes: "", context: { searchQuery: "Pipelining" } }).description)
    .toBe("Saved from the search “Pipelining”.");
});

it("carries the exact file from review into a plain bookmark and an editable report finding", () => {
  const entry = { containerPath:"/case/image.E01",entryPath:"/Records/note.txt",isDir:false,size:90,name:"note.txt" };
  const path = entry.containerPath + "::" + entry.entryPath;
  const bookmark: ProjectBookmark = {target_type:"file",id:"bm1",target_path:path,name:entry.name,created_at:"2026-01-03",created_by:"Examiner"};
  const other = { ...bookmark, id:"bm2", target_path:"/case/archive.ad1::note.txt",notes:"Annotated" };
  const [findings,setFindings] = createSignal<Finding[]>([bookmarkFinding(other)]);
  const [bookmarks,setBookmarks] = createSignal<ProjectBookmark[]>([other]);
  const [editing,setEditing] = createSignal(false);
  wizard.mockReturnValue({props:{get bookmarks(){return bookmarks();}},findings,setFindings});
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(() => <>
    <ViewerHeader entry={entry} effectiveMode={() => "text"} effectiveCanPreview={() => true}
      previewLoading={() => false} detectedFormat={() => null} onPreview={vi.fn()} onClosePreview={vi.fn()}
      onBookmarkEntry={file => { expect(file).toBe(entry); setEditing(true); }}/>
    {editing() && <BookmarkEditDialog creating bookmark={bookmark} onCancel={() => setEditing(false)}
      onSave={(_,updates) => {setBookmarks([other,{...bookmark,...updates}]);setEditing(false);}}/>}
    <BookmarkFindings />
  </>,host);
  try {
    expect(host.textContent).toContain("image.E01");
    expect(host.textContent).toContain("/Records");
    host.querySelector<HTMLButtonElement>('[title="Bookmark this file"]')!.click();
    const dialog = host.querySelector('[role="dialog"]')!;
    expect(dialog.textContent).toContain(path);
    dialog.dispatchEvent(new KeyboardEvent("keydown",{key:"Enter",metaKey:true,bubbles:true}));
    expect(host.textContent).toContain("1 of 2 included");
    host.querySelector<HTMLButtonElement>('[aria-label="Add note.txt to findings"]')!.click();
    expect(findings()[1].artifact_paths).toEqual([path]);
    expect(host.textContent).toContain("2 of 2 included");
    expect(host.querySelector('[aria-label="Add note.txt to findings"]')).toBeNull();
    setFindings(prev => prev.slice(0,1));
    expect(host.textContent).toContain("1 of 2 included");
    expect(bookmarks()).toHaveLength(2);
  } finally { dispose(); host.remove(); }
});
