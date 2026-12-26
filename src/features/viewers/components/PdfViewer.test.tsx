// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { describe, it, expect, beforeEach, vi } from "vitest";
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { PdfViewer } from "./PdfViewer";

vi.mock("@/utils/platform", () => ({
  isTauri: true,
}));

// Mock pdfjs-dist before importing anything that depends on it
vi.mock("pdfjs-dist", () => ({
  GlobalWorkerOptions: { workerSrc: "" },
}));

// Mock the pdfHelpers module
const mockLoadPdfDocument = vi.fn();
const mockRenderPdfPage = vi.fn();
const mockGenerateThumbnailsBatch = vi.fn();

vi.mock("./pdf/pdfHelpers", () => ({
  loadPdfDocument: (...args: any[]) => mockLoadPdfDocument(...args),
  renderPdfPage: (...args: any[]) => mockRenderPdfPage(...args),
  generateThumbnailsBatch: (...args: any[]) => mockGenerateThumbnailsBatch(...args),
}));

// Mock solid-primitives modules used by PdfViewer
vi.mock("@solid-primitives/resize-observer", () => ({
  createResizeObserver: vi.fn(),
}));

vi.mock("@solid-primitives/scheduled", () => ({
  debounce: (fn: () => void) => fn,
}));

vi.mock("@solid-primitives/event-listener", () => ({
  makeEventListener: vi.fn(),
}));

// Helper to render and return the container
function renderComponent(component: () => any) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const dispose = render(component, container);
  return { container, dispose };
}

// Wait for async updates
const tick = (ms = 50) => new Promise(resolve => setTimeout(resolve, ms));

// Create a mock PDFDocumentProxy
function createMockPdfDoc(numPages: number = 5) {
  const mockPage = {
    getViewport: vi.fn(() => ({ width: 612, height: 792, scale: 1 })),
    render: vi.fn(() => ({ promise: Promise.resolve(), cancel: vi.fn() })),
  };

  return {
    numPages,
    getPage: vi.fn(() => Promise.resolve(mockPage)),
    destroy: vi.fn(),
  };
}

describe("PdfViewer", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
    mockLoadPdfDocument.mockReset();
    mockRenderPdfPage.mockReset();
    mockGenerateThumbnailsBatch.mockReset();
    mockRenderPdfPage.mockResolvedValue(undefined);
    mockGenerateThumbnailsBatch.mockResolvedValue([]);
  });

  describe("loading state", () => {
    it("shows loading spinner initially", () => {
      mockLoadPdfDocument.mockReturnValue(new Promise(() => {}));

      const { container } = renderComponent(() => (
        <PdfViewer path="/evidence/report.pdf" />
      ));

      expect(container.textContent).toContain("Loading PDF...");
    });

    it("calls loadPdfDocument with correct path", async () => {
      const mockDoc = createMockPdfDoc(3);
      mockLoadPdfDocument.mockResolvedValueOnce(mockDoc);

      renderComponent(() => <PdfViewer path="/evidence/report.pdf" />);
      await tick();

      expect(mockLoadPdfDocument).toHaveBeenCalledWith("/evidence/report.pdf", undefined);
    });

    it("passes an evidence source to loadPdfDocument when provided", async () => {
      const mockDoc = createMockPdfDoc(3);
      mockLoadPdfDocument.mockResolvedValueOnce(mockDoc);
      const source = {
        containerPath: "/evidence/image.ad1",
        entryPath: "docs/report.pdf",
        containerType: "ad1",
        size: 4096,
      };

      renderComponent(() => <PdfViewer path="/evidence/report.pdf" source={source} />);
      await tick();

      expect(mockLoadPdfDocument).toHaveBeenCalledWith("/evidence/report.pdf", source);
    });
  });

  describe("successful render", () => {
    it("fits to the page viewport and leaves keyboard navigation in forms alone", async () => {
      const doc = createMockPdfDoc(4);
      mockLoadPdfDocument.mockResolvedValueOnce(doc);
      const { container, dispose } = renderComponent(() => <PdfViewer path="/test.pdf" />);
      try {
        const viewer = container.querySelector<HTMLElement>('[aria-label="PDF viewer"]')!;
        const viewport = viewer.querySelector<HTMLElement>(".overflow-auto")!;
        Object.defineProperty(viewport, "clientWidth", { value: 650 });
        await vi.waitFor(() => expect(mockRenderPdfPage).toHaveBeenCalledOnce());
        expect(mockRenderPdfPage.mock.calls[0][2]).toBe(650);
        const right = () => new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true });
        viewer.querySelector("input")!.dispatchEvent(right());
        window.dispatchEvent(right());
        expect(viewer.textContent).toContain("Page 1 of 4");
        viewport.scrollTop = 170;
        viewer.dispatchEvent(right());
        expect(viewer.textContent).toContain("Page 2 of 4");
        expect(viewport.scrollTop).toBe(0);
      } finally {
        dispose();
      }
    });

    it("displays page info after loading", async () => {
      const mockDoc = createMockPdfDoc(10);
      mockLoadPdfDocument.mockResolvedValueOnce(mockDoc);

      const { container } = renderComponent(() => (
        <PdfViewer path="/evidence/report.pdf" />
      ));
      await tick();

      // Should show current page and total pages somewhere
      expect(container.textContent).toContain("1");
      expect(container.textContent).toContain("10");
    });

    it("renders a canvas element for PDF pages", async () => {
      const mockDoc = createMockPdfDoc(5);
      mockLoadPdfDocument.mockResolvedValueOnce(mockDoc);

      const { container } = renderComponent(() => (
        <PdfViewer path="/evidence/report.pdf" />
      ));
      await tick();

      const canvas = container.querySelector("canvas");
      expect(canvas).not.toBeNull();
    });

    it("initializes with page 1 after loading", async () => {
      const mockDoc = createMockPdfDoc(3);
      mockLoadPdfDocument.mockResolvedValueOnce(mockDoc);

      const { container } = renderComponent(() => (
        <PdfViewer path="/evidence/report.pdf" />
      ));
      await tick();

      // After loading, should display page 1 info (canvas rendering may skip in jsdom)
      expect(container.textContent).toContain("1");
      expect(container.textContent).toContain("3");
    });

    it("generates thumbnails in background", async () => {
      const mockDoc = createMockPdfDoc(5);
      mockLoadPdfDocument.mockResolvedValueOnce(mockDoc);

      renderComponent(() => <PdfViewer path="/evidence/report.pdf" />);
      await tick();

      expect(mockGenerateThumbnailsBatch).toHaveBeenCalledWith(
        mockDoc,
        3,
        expect.any(Function)
      );
    });

    it("displays the file path in status bar", async () => {
      const mockDoc = createMockPdfDoc(3);
      mockLoadPdfDocument.mockResolvedValueOnce(mockDoc);

      const { container } = renderComponent(() => (
        <PdfViewer path="/evidence/docs/report.pdf" />
      ));
      await tick();

      expect(container.textContent).toContain("/evidence/docs/report.pdf");
    });
  });

  describe("error state", () => {
    it("shows error message when PDF loading fails", async () => {
      mockLoadPdfDocument.mockRejectedValueOnce(new Error("Invalid PDF format"));

      const { container } = renderComponent(() => (
        <PdfViewer path="/evidence/corrupt.pdf" />
      ));
      await tick();

      expect(container.textContent).toContain("Failed to load PDF");
      expect(container.textContent).toContain("Invalid PDF format");
    });

    it("shows try again button on error", async () => {
      mockLoadPdfDocument.mockRejectedValueOnce(new Error("Read error"));

      const { container } = renderComponent(() => (
        <PdfViewer path="/evidence/bad.pdf" />
      ));
      await tick();

      expect(container.textContent).toContain("Try Again");
    });

    it("retries loading when try again button clicked", async () => {
      mockLoadPdfDocument.mockRejectedValueOnce(new Error("Temporary error"));

      const { container } = renderComponent(() => (
        <PdfViewer path="/evidence/report.pdf" />
      ));
      await tick();

      expect(container.textContent).toContain("Failed to load PDF");

      // Now mock success
      const mockDoc = createMockPdfDoc(3);
      mockLoadPdfDocument.mockResolvedValueOnce(mockDoc);

      const retryBtn = Array.from(container.querySelectorAll("button")).find(
        (b) => b.textContent?.includes("Try Again")
      ) as HTMLButtonElement;
      expect(retryBtn).toBeDefined();
      retryBtn.click();
      await tick();

      // Should now have a canvas
      const canvas = container.querySelector("canvas");
      expect(canvas).not.toBeNull();
    });

    it("ignores stale PDF loads after the selected path changes", async () => {
      let resolveSlow: (value: ReturnType<typeof createMockPdfDoc>) => void = () => {};
      const slowDoc = createMockPdfDoc(2);
      const currentDoc = createMockPdfDoc(7);
      const slowLoad = new Promise<ReturnType<typeof createMockPdfDoc>>((resolve) => {
        resolveSlow = resolve;
      });

      mockLoadPdfDocument.mockImplementation((path) => {
        if (path === "/evidence/slow.pdf") return slowLoad;
        if (path === "/evidence/current.pdf") return Promise.resolve(currentDoc);
        return Promise.reject(new Error(`Unexpected path: ${path}`));
      });

      const [path, setPath] = createSignal("/evidence/slow.pdf");
      const { container } = renderComponent(() => <PdfViewer path={path()} />);
      await tick();

      setPath("/evidence/current.pdf");
      await tick();

      expect(container.textContent).toContain("7");
      expect(container.textContent).toContain("/evidence/current.pdf");

      resolveSlow(slowDoc);
      await tick();

      expect(slowDoc.destroy).toHaveBeenCalled();
      expect(container.textContent).toContain("7");
      expect(container.textContent).toContain("/evidence/current.pdf");
      expect(container.textContent).not.toContain("/evidence/slow.pdf");
    });
  });

  describe("cleanup", () => {
    it("destroys PDF document on unmount", async () => {
      const mockDoc = createMockPdfDoc(3);
      mockLoadPdfDocument.mockResolvedValueOnce(mockDoc);

      const { dispose } = renderComponent(() => (
        <PdfViewer path="/evidence/report.pdf" />
      ));
      await tick();

      dispose();

      expect(mockDoc.destroy).toHaveBeenCalled();
    });
  });

  describe("optional class", () => {
    it("applies custom class when provided", async () => {
      const mockDoc = createMockPdfDoc(3);
      mockLoadPdfDocument.mockResolvedValueOnce(mockDoc);

      const { container } = renderComponent(() => (
        <PdfViewer path="/evidence/report.pdf" class="custom-pdf" />
      ));
      await tick();

      const viewer = container.firstElementChild;
      expect(viewer?.classList.contains("custom-pdf")).toBe(true);
    });
  });
});

import { ViewerContext, ViewerMemory, documentKey } from "@/features/workspace/components/investigation/viewerMemory";
it("opens the saved PDF page on a mounted canvas and serializes rapid navigation",async()=>{
 const memory=new ViewerMemory(vi.fn());
 memory.put(documentKey("/test.pdf"),{page:2,zoom:1.5});
 const doc=createMockPdfDoc(6);
 mockLoadPdfDocument.mockResolvedValue(doc);
 let release!:()=>void;
 mockRenderPdfPage.mockReset().mockImplementationOnce(()=>new Promise<void>(resolve=>{release=resolve;})).mockResolvedValue(undefined);
 const {container,dispose}=renderComponent(()=><ViewerContext.Provider value={memory}><PdfViewer path="/test.pdf"/></ViewerContext.Provider>);
 try{
  await vi.waitFor(()=>expect(mockRenderPdfPage).toHaveBeenCalledOnce());
  expect(doc.getPage).toHaveBeenCalledWith(2);
  expect(mockRenderPdfPage.mock.calls[0][1]).toBe(container.querySelector("canvas"));
  expect(mockRenderPdfPage.mock.calls[0][3]).toBe(1.5);
  const next=container.querySelector<HTMLButtonElement>('button[title^="Next page"]')!;
  next.click();next.click();release();
  await vi.waitFor(()=>expect(doc.getPage).toHaveBeenCalledWith(4));
  expect(memory.get(documentKey("/test.pdf"))?.page).toBe(4);
 }finally{dispose();}
});
