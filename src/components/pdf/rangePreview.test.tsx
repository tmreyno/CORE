import { beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { PdfViewer } from "./PdfViewerComponent";

const pdf = vi.hoisted(() => ({
  loadPdfDocument: vi.fn(),
  generateThumbnail: vi.fn(),
  generateThumbnailsBatch: vi.fn(),
  renderPdfPage: vi.fn(),
}));
vi.mock("./pdfHelpers", () => pdf);
vi.mock("pdfjs-dist", () => ({ GlobalWorkerOptions: { workerSrc: "" } }));
vi.mock("../../utils/platform", () => ({ isTauri: true }));
vi.mock("@solid-primitives/resize-observer", () => ({ createResizeObserver: vi.fn() }));

beforeEach(() => vi.clearAllMocks());

it("loads only nearby thumbnails and clears the canvas on a late read failure", async () => {
  let fail!: (reason: Error) => void;
  const doc = { numPages: 1450, getPage: vi.fn().mockResolvedValue({}) };
  const cancel = vi.fn();
  pdf.loadPdfDocument.mockImplementation(() => Object.assign(Promise.resolve(doc), {
    isRanged: () => true,
    onRangeError: (callback: typeof fail) => { fail = callback; },
    cancel,
  }));
  pdf.generateThumbnail.mockResolvedValue("data:image/png;base64,eA==");
  const container = document.createElement("div");
  document.body.appendChild(container);
  const dispose = render(() => <PdfViewer path="report.pdf" focusPage={500} />, container);
  try {
    await vi.waitFor(() => expect(pdf.renderPdfPage).toHaveBeenCalled());
    expect(pdf.generateThumbnailsBatch).not.toHaveBeenCalled();
    expect(pdf.generateThumbnail.mock.calls.map(call => call[1])).toEqual([498, 499, 500, 501, 502]);
    expect(container.textContent).toContain("Pages loaded on demand");
    expect(container.querySelector("canvas")).not.toBeNull();
    container.querySelector<HTMLButtonElement>('button[title^="Next page"]')!.click();
    await vi.waitFor(() => expect(pdf.generateThumbnail).toHaveBeenCalledTimes(6));
    expect(pdf.generateThumbnail).toHaveBeenLastCalledWith(doc, 503);
    fail(new Error("Cannot read image segment 4"));
    expect(container.textContent).toContain("Cannot read image segment 4");
    expect(container.textContent).toContain("Try Again");
    expect(container.querySelector("canvas")).toBeNull();
    expect(cancel).toHaveBeenCalledOnce();
  } finally {
    dispose();
    container.remove();
  }
});

it("cancels a pending worker on unmount", () => {
  const cancel = vi.fn();
  pdf.loadPdfDocument.mockImplementation(() => Object.assign(new Promise(() => {}), { cancel }));
  const dispose = render(() => <PdfViewer path="test.pdf" />, document.createElement("div"));
  dispose();
  expect(cancel).toHaveBeenCalledOnce();
});
