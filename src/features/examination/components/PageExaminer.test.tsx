import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import PageExaminer from "./PageExaminer";
import type { PageProgress, PageReport } from "../api/pageExamination";

const api = vi.hoisted(() => ({
  open: vi.fn(),
  status: vi.fn(),
  recognize: vi.fn(),
  cancel: vi.fn(),
  text: vi.fn(),
}));
const pdf = vi.hoisted(() => ({
  loadPdfDocument: vi.fn(),
  renderPdfPage: vi.fn(),
  generateThumbnailsBatch: vi.fn(),
}));
vi.mock("../api/pageExamination", () => ({ pageExamination: api }));
vi.mock("@/utils/platform", () => ({ isTauri: true }));
vi.mock("pdfjs-dist", () => ({ GlobalWorkerOptions: { workerSrc: "" } }));
vi.mock("@/features/viewers/components/pdf/pdfHelpers", () => pdf);
vi.mock("@solid-primitives/resize-observer", () => ({ createResizeObserver: vi.fn() }));

const entry = {
  name: "CO.pdf",
  entryPath: "Class/CO.pdf",
  containerPath: "/case/Disk 02.ad1",
  containerType: "ad1",
  dataAddr: 12345,
  itemAddr: 6789,
  size: 3297756,
  isDir: false,
};
const pages = new Map<number, string>();
let job: PageProgress | null;
let host: HTMLDivElement;
let dispose: () => void;
const openPage = vi.fn();

beforeEach(() => {
  vi.resetAllMocks();
  pages.clear();
  job = null;
  host = document.createElement("div");
  document.body.appendChild(host);
  openPage.mockImplementation(async (number: number) => ({ number }));
  pdf.loadPdfDocument.mockResolvedValue({ numPages: 122, getPage: openPage, destroy: vi.fn() });
  api.open.mockResolvedValue({ id: "pdf", pageCount: 122 });
  api.status.mockImplementation(async (_id: string, query: string, offset: number): Promise<PageReport> => {
    const numbers = [...pages.keys()].filter((n) =>
      pages.get(n)!.replace(/\s+/g, " ").toLowerCase().includes(query.toLowerCase()),
    );
    return {
      cache: {
        recognized: pages.size,
        empty: 0,
        failed: 0,
        sampled: [...pages.keys()].filter((p) => p <= 3).length,
        matches: numbers.length,
        hits: numbers.slice(offset, offset + 24).map((page) => ({ page, status: "ocr" })),
      },
      job,
    };
  });
  api.text.mockImplementation(async (_id: string, page: number) =>
    pages.has(page) ? { status: "ocr", text: pages.get(page) } : null,
  );
});
afterEach(() => {
  dispose?.();
  host.remove();
});

function mount(query?: string, initialId?: string) {
  const bookmark = vi.fn();
  dispose = render(
    () => <PageExaminer entry={entry} query={query} initialId={initialId} onBookmark={bookmark} />,
    host,
  );
  return bookmark;
}
function button(label: string) {
  return Array.from(host.querySelectorAll("button")).find((b) => b.textContent === label)!;
}
function type(input: HTMLInputElement, value: string) {
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
}
const find = () => host.querySelector<HTMLInputElement>('input[type="search"]')!;

it("uses the full narrow pane for either scan or text without losing the page", async () => {
  let resize!: (width: number) => void;
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(callback: ResizeObserverCallback) {
        resize = (width) =>
          callback([{ contentRect: { width } } as ResizeObserverEntry], this as ResizeObserver);
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  try {
    pages.set(2, "Database");
    pages.set(3, "Database management");
    const save = mount("database", "page:2");
    await vi.waitFor(() => expect(openPage).toHaveBeenLastCalledWith(2));
    resize(465);
    const panel = host.querySelector("aside")!;
    const view = () => host.querySelector('[aria-label="Page view"]');
    expect(panel.classList.contains("invisible")).toBe(true);
    expect(view()?.textContent).toContain("2 hits");
    view()!.querySelectorAll("button")[1].click();
    expect(panel.classList.contains("invisible")).toBe(false);
    panel.querySelector<HTMLButtonElement>('[aria-label="Go to page 3"]')!.click();
    await vi.waitFor(() => expect(host.textContent).toContain("Database management"));
    button("PDF · 3").click();
    expect(panel.classList.contains("invisible")).toBe(true);
    button("Bookmark page").click();
    expect(save).toHaveBeenCalledWith(expect.objectContaining({ id: "page:3" }));
    resize(960);
    expect(view()).toBeNull();
    expect(panel.classList.contains("invisible")).toBe(false);
    expect(pdf.loadPdfDocument).toHaveBeenCalledOnce();
    expect(api.recognize).not.toHaveBeenCalled();
  } finally {
    vi.unstubAllGlobals();
  }
});

it("resolves an existing search sample to its specific page without reloading the PDF", async () => {
  api.recognize.mockImplementation(async () => {
    pages.set(2, "COMPUTER\n ORGANISATION <note>");
  });
  const bookmark = mount('content:"computer organisation"');
  await vi.waitFor(() => expect(host.querySelector("mark")?.textContent).toBe("COMPUTER\n ORGANISATION"));
  expect(api.recognize).toHaveBeenCalledWith("pdf", 1, 3, false);
  expect(host.querySelector("note")).toBeNull();
  // A pending first paint can defer the canvas jump by one animation frame.
  await vi.waitFor(() => expect(openPage).toHaveBeenLastCalledWith(2));
  expect(pdf.loadPdfDocument).toHaveBeenCalledOnce();
  expect(pdf.generateThumbnailsBatch).not.toHaveBeenCalled();
  button("Bookmark page").click();
  expect(bookmark).toHaveBeenCalledWith(
    expect.objectContaining({ id: "page:2", kind: "page", description: expect.stringContaining("<note>") }),
  );
});

it("opens the saved page directly, supports literal local search, and synchronizes toolbar navigation", async () => {
  pages.set(2, "Addressing modes");
  pages.set(4, "Memory hierarchy (cache)");
  pages.set(8, "Cache");
  const bookmark = mount("cache", "page:4");
  await vi.waitFor(() => expect(openPage).toHaveBeenCalledWith(4));
  expect(api.recognize).not.toHaveBeenCalled();
  host.querySelector<HTMLButtonElement>('[aria-label="Go to page 8"]')!.click();
  await vi.waitFor(() => expect(host.querySelector("mark")?.textContent).toBe("Cache"));
  await vi.waitFor(() => expect(openPage).toHaveBeenLastCalledWith(8));
  type(find(), "(cache)");
  await vi.waitFor(() => expect(host.querySelector("mark")?.textContent).toBe("(cache)"));
  await vi.waitFor(() => expect(openPage).toHaveBeenLastCalledWith(4));
  host.querySelector<HTMLButtonElement>('button[title^="Next page"]')!.click();
  await vi.waitFor(() => expect(api.text).toHaveBeenCalledWith("pdf", 5));
  button("Bookmark page").click();
  expect(bookmark).toHaveBeenCalledWith(
    expect.objectContaining({ id: "page:5", description: "Original PDF · Page 5" }),
  );
  expect(pdf.loadPdfDocument).toHaveBeenCalledOnce();
  expect(api.recognize).not.toHaveBeenCalled();
});

it("checks ranges and keeps completed text after stopping background recognition", async () => {
  api.recognize.mockImplementation(async () => {
    pages.set(4, "Memory hierarchy");
    job = {
      id: "pdf",
      running: true,
      cancelled: false,
      error: null,
      current: 5,
      first: 4,
      last: 9,
      processed: 1,
      skipped: 0,
      failed: 0,
    };
  });
  api.cancel.mockImplementation(async () => {
    job = { ...job!, running: false, cancelled: true };
  });
  mount();
  await vi.waitFor(() => expect(host.textContent).toContain("0 of 122 pages checked"));
  const [start, end] = host.querySelectorAll<HTMLInputElement>("label input[type=number]");
  type(start, "4");
  expect(button("Recognize pages").disabled).toBe(true);
  type(end, "9");
  button("Recognize pages").click();
  await vi.waitFor(() => expect(host.textContent).toContain("Stop after page"));
  expect(api.recognize).toHaveBeenCalledWith("pdf", 4, 9, false);
  button("Stop after page").click();
  await vi.waitFor(() => expect(host.textContent).toContain("Stopped"));
  expect(api.cancel).toHaveBeenCalledWith("pdf");
  host.querySelector<HTMLButtonElement>('[aria-label="Go to page 4"]')!.click();
  await vi.waitFor(() => expect(host.textContent).toContain("Memory hierarchy"));
});

it("keeps the source viewer usable after a cache error and retries registration", async () => {
  api.open.mockRejectedValueOnce(new Error("Open a project first"));
  mount();
  await vi.waitFor(() => expect(host.textContent).toContain("Open a project first"));
  expect(pdf.loadPdfDocument).toHaveBeenCalledOnce();
  button("Retry").click();
  await vi.waitFor(() => expect(host.textContent).toContain("0 of 122 pages checked"));
  expect(api.open).toHaveBeenCalledTimes(2);
  expect(api.recognize).not.toHaveBeenCalled();
});

it("keeps the saved page when its query matches an earlier page in the open PDF", async () => {
  pages.set(2, "shared term on the earlier page");
  pages.set(8, "shared term on the saved page");
  const [focus, setFocus] = createSignal({ id: "page:4", query: "" });
  const bookmark = vi.fn();
  dispose = render(
    () => <PageExaminer entry={entry} initialId={focus().id} query={focus().query} onBookmark={bookmark} />,
    host,
  );
  await vi.waitFor(() => expect(openPage).toHaveBeenCalledWith(4));
  setFocus({ id: "page:8", query: "shared term" });
  await vi.waitFor(() => expect(host.textContent).toContain("2 matching pages"));
  await vi.waitFor(() => expect(host.querySelector("mark")?.textContent).toBe("shared term"));
  button("Bookmark page").click();
  expect(bookmark).toHaveBeenCalledWith(
    expect.objectContaining({
      id: "page:8",
      description: expect.stringContaining("on the saved page"),
    }),
  );
  expect(pdf.loadPdfDocument).toHaveBeenCalledOnce();
});
