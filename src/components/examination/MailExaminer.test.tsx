import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { createSignal } from "solid-js";
import { mockInvoke } from "../../__tests__/setup";
import type { MailExamination, MailMessage } from "../../api/mailExamination";
import MailExaminer from "./MailExaminer";
import { organizeMail } from "./mailReview";
import { evidenceEvents } from "./navigation";

const entry = {
  containerPath: "/case/disk.E01", entryPath: "/mail.ost", name: "mail.ost",
  size: 1000, isDir: false, dataAddr: 255,
};

const first: MailMessage = {
  id: "mapi-001", subject: "Alpha", folder: 3, body: "A meeting", sender: "Alex <alex@example.test>",
  to: "Morgan", cc: "Finance", bcc: "", sent: "2024-02-01T00:00:00Z", received: null,
  truncated: false, incompleteAttachments: false, attachments: [],
};
const second: MailMessage = {
  ...first, id: "mapi-002", subject: "Beta", sender: "Morgan", to: "Alex", cc: "", folder: 2,
  sent: "2023-01-01T02:03:04Z", body: "Receipt [42] <img onerror=fail>",
  attachments: [{ name: "copy.txt", mime: "text/plain", size: 12, preview: "<b>literal text</b>" }],
};
const sample: MailExamination = {
  folders: [
    { id: 1, name: "Work", parent: null }, { id: 2, name: "Sent Items", parent: null },
    { id: 3, name: "Inbox", parent: 1 }, { id: 4, name: "Unused", parent: null },
  ],
  messages: [first, second], skipped: 0, truncated: false,
};

let dispose: () => void;
const host = document.createElement("div");
beforeEach(() => {
  document.body.appendChild(host);
  mockInvoke.mockReset();
});
afterEach(() => {
  dispose?.();
  host.remove();
});
function button(name: string) {
  const result = Array.from(host.querySelectorAll("button")).find((b) =>
    b.getAttribute("aria-label") === name || b.textContent?.trim() === name);
  expect(result, name).toBeDefined();
  return result!;
}
function type(label: string, text: string) {
  const input = host.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
  input.value = text;
  input.dispatchEvent(new Event("input", { bubbles: true }));
}
const reader = () => host.querySelector("article")!;
async function open(mail = sample, query = "", initialId?: string) {
  mockInvoke.mockResolvedValueOnce(mail);
  const bookmark = vi.fn();
  const timeline = vi.fn();
  dispose = render(() => <MailExaminer entry={entry} query={query} initialId={initialId}
    onBookmark={bookmark} onTimeline={timeline} />, host);
  await vi.waitFor(() => expect(host.querySelector('[aria-label="Messages"]')).toBeTruthy());
  return { bookmark, timeline };
}

it("selects the matching message, keeps markup inert, and bookmarks the exact source record", async () => {
  const { bookmark, timeline } = await open(sample, 'content:"Receipt [42]"');
  expect(mockInvoke).toHaveBeenCalledWith("examine_mail", {
    containerPath: entry.containerPath, entryPath: entry.entryPath, dataAddr: 255, size: 1000,
  });
  expect(reader().querySelector("mark")?.textContent).toBe("Receipt [42]");
  expect(reader().textContent).toContain("Sent Items");
  expect(reader().textContent).toContain("2023-01-01 02:03:04 UTC");
  reader().querySelector("summary")?.click();
  expect(reader().querySelector("pre")?.textContent).toBe("<b>literal text</b>");
  expect(reader().querySelector("img, b")).toBeNull();
  button("Bookmark message").click();
  button("Add to timeline").click();
  const item = bookmark.mock.calls[0][0];
  expect(item).toMatchObject({ id: second.id, title: "Beta", kind: "message", timestamp: second.sent });
  expect(item.description).toContain("copy.txt");
  expect(timeline).toHaveBeenCalledWith(item);
});

it("filters within a nested folder and searches each participant separately", async () => {
  await open();
  button("Folders").click();
  expect(host.textContent).not.toContain("Unused");
  button("Work").click();
  expect(reader().textContent).toContain("Work / Inbox");
  expect(host.textContent).toContain("1 of 2");
  button("Clear all").click();
  button("Filters").click();
  type("Sender", "alex@example");
  type("Recipient", "finance");
  expect(reader().textContent).toContain("Alpha");
  type("Sender", "Morgan");
  expect(host.textContent).toContain("No individual message");
  button("Clear filters").click();
  host.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
  expect(reader().textContent).toContain("Beta");
  expect(mockInvoke).toHaveBeenCalledTimes(1);
});

it("restores by stable ID even when the saved message is on a later page", async () => {
  const rows = Array.from({ length: 63 }, (_, i) => ({ ...first, id: String(i), subject: `Message ${i}` }));
  await open({ ...sample, messages: rows }, "different query", "54");
  expect(reader().textContent).toContain("Message 54");
  button("Previous").click();
  expect(reader().textContent).toContain("Message 0");
  button("Next").click();
  expect(reader().textContent).toContain("Message 50");
});

it("warns when the saved record is unavailable instead of silently attributing another message", async () => {
  await open({ ...sample, skipped: 2 }, "", "missing");
  expect(host.textContent).toContain("saved message is unavailable");
  expect(host.textContent).toContain("2 unreadable");
  expect(reader()).toBeNull();
  button("Browse available messages").click();
  expect(reader().textContent).toContain("Alpha");
});

it("ignores a late response after a different evidence file opens", async () => {
  let complete!: (value: MailExamination) => void;
  const [path, setPath] = createSignal("a.ost");
  mockInvoke.mockReturnValueOnce(new Promise((resolve) => { complete = resolve; }));
  mockInvoke.mockResolvedValueOnce({ ...sample, messages: [second] });
  dispose = render(() => <MailExaminer entry={{ ...entry, entryPath: path() }} onBookmark={vi.fn()} />, host);
  setPath("b.ost");
  await vi.waitFor(() => expect(reader()?.textContent).toContain("Beta"));
  complete({ ...sample, messages: [first] });
  await Promise.resolve();
  expect(reader().textContent).toContain("Beta");
});

it("keeps messages navigable when the folder graph is damaged", () => {
  const review = organizeMail({ ...sample, folders: [
    { id: 3, name: "A", parent: 1 }, { id: 1, name: "B", parent: 3 },
  ] });
  expect(review.rows[0].folders).toEqual([1, 3]);
  expect(review.rows[1].path).toBe("Folder 2");
});

it("keeps ambiguous source times out of the evidence timeline", async () => {
  const sent = "2024-02-01T12:00:00";
  const { bookmark } = await open({ ...sample, messages: [{ ...first, sent }] });
  expect(reader().textContent).toContain(sent);
  expect(reader().textContent).not.toContain("Add to timeline");
  button("Bookmark message").click();
  expect(bookmark.mock.calls[0][0].timestamp).toBeUndefined();
  const timestamp = "2024-02-01T12:00:00.1234567Z";
  const events = evidenceEvents([sent, "2024-02-31T12:00:00Z", timestamp].map((time, i) => ({
    id: String(i), name: first.subject, created_at: timestamp, created_by: "test",
    target_type: "file", target_path: entry.entryPath,
    context: { entry, timeline: true, examination: {id:first.id, timestamp:time} },
  })));
  expect(events.map(e => e.timestamp)).toEqual([timestamp]);
});

it("retries failed reads and highlights matching text in a single message without a redundant folder pane", async () => {
  mockInvoke.mockRejectedValueOnce("Read failed");
  mockInvoke.mockResolvedValueOnce({ ...sample, folders: [], messages: [{ ...second, folder: null }] });
  dispose = render(() => <MailExaminer entry={{ ...entry, name: "mail.msg", entryPath: "/mail.msg" }}
    query="Receipt" onBookmark={vi.fn()} />, host);
  await vi.waitFor(() => expect(host.querySelector('[role="alert"]')?.textContent).toBe("Read failed"));
  button("Retry").click();
  await vi.waitFor(() => expect(reader()?.querySelector("mark")?.textContent).toBe("Receipt"));
  expect(host.querySelector('[aria-label="Messages"]')).toBeNull();
  expect(host.querySelector('[aria-label="Folders"]')).toBeNull();
});
