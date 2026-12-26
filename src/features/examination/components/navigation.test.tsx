import { expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { createSignal } from "solid-js";
import type { ProjectBookmark } from "@/types/project";
import { Timeline } from "@/features/workspace/components/investigation/Workspace";
import { bookmarkFinding } from "@/features/reporting/components/report/wizard/utils/bookmarkFinding";
import { pageResult, pageTerm } from "@/features/search/components/RecognizedPages";
import {
  evidenceEvents,
  examinationTerm,
  examinerFor,
  savedFocus,
} from "./navigation";

const context = {
  entry: { containerPath: "/image.E01", name: "Mailbox.ost" },
  examination: {
    kind: "message",
    id: "mapi-204",
    title: "Report",
    timestamp: "2015-03-23T18:44:31.719Z",
  },
  searchQuery: "coverage:mail AND content:secured",
  coverage: "mail",
  timeline: true,
};
const finding = {
  id: "bm",
  name: "Report",
  target_path: "/image.E01::Mailbox.ost",
  context,
} as unknown as ProjectBookmark;

it("keeps the record identifier and evidence time distinct from the investigator's activity", () => {
  expect(savedFocus(context)).toMatchObject({
    initialId: "mapi-204",
    query: context.searchQuery,
    coverage: "mail",
  });
  expect(examinerFor(context.entry as Parameters<typeof examinerFor>[0])).toBe(
    "message",
  );
  const events = evidenceEvents([finding]);
  expect(events).toHaveLength(1);
  expect(events[0]).toMatchObject({
    timestamp: context.examination.timestamp,
    details: { recordId: "mapi-204", bookmarkId: "bm" },
  });
  expect(
    evidenceEvents([{ ...finding, context: { ...context, timeline: false } }]),
  ).toEqual([]);
  expect(
    evidenceEvents([
      {
        ...finding,
        context: {
          ...context,
          examination: { ...context.examination, timestamp: "invalid" },
        },
      },
    ]),
  ).toEqual([]);
  const report = bookmarkFinding(finding);
  expect(report.description).toContain("Source record mapi-204.");
  expect(report.timestamps).toEqual([context.examination.timestamp]);
});

it("brings a newly sent source event into view even when old and filtered out", () => {
  const root = document.body.appendChild(document.createElement("div"));
  const [request, setRequest] = createSignal(0);
  const open = vi.fn();
  const dispose = render(
    () => (
      <Timeline
        events={evidenceEvents([finding])}
        open={open}
        canOpen={() => true}
        evidenceRequest={request()}
        onRequestHandled={() => setRequest(0)}
      />
    ),
    root,
  );
  try {
    const input = root.querySelector("input")!;
    input.value = "missing";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    expect(root.textContent).toContain("0 recorded events");
    setRequest(1);
    expect(input.value).toBe("");
    expect(root.querySelector("select")!.value).toBe("Evidence events");
    expect(root.textContent).toContain("1 recorded event");
  } finally {
    dispose();
    root.remove();
  }
});

it("routes literal OCR terms to the right AD1 stream and keeps unrelated filters out", () => {
  expect(examinationTerm(context.searchQuery)).toBe("secured");
  expect(
    examinationTerm("coverage:forensic AND extension:lnk AND content:Bonjour"),
  ).toBe("Bonjour");
  expect(pageTerm('coverage:ocr AND content:"Memory Hierarchy"', {})).toBe(
    "Memory Hierarchy",
  );
  for (const raw of [
    "name:document",
    "coverage:mail AND content:secured",
    "content:planning OR code",
    "*.pdf",
  ]) {
    expect(pageTerm(raw, {})).toBe("");
  }
  for (const filter of [
    { searchContent: false },
    { caseSensitive: true },
    { fileTypes: ["txt"] },
    { useRegex: true },
  ]) {
    expect(pageTerm("project", filter)).toBe("");
  }
  const result = pageResult({
    containerPath: "/case.ad1",
    path: "docs/CO.pdf",
    size: 6875,
    itemAddr: 200,
    dataAddr: 340,
    page: 4,
    excerpt: "Memory Hierarchy",
  });
  expect(result).toMatchObject({
    pageAddress: { itemAddr: 200, dataAddr: 340 },
    pageNumber: 4,
    coverage: "ocr",
    name: "CO.pdf",
    containerPath: "/case.ad1",
  });
});
