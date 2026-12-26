import { untrack, useContext } from "solid-js";
import { ViewerContext,documentKey } from "@/features/workspace/components/investigation/viewerMemory";
// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal, createEffect, on, onCleanup, onMount } from "solid-js";
import type { PdfViewerProps } from "./types";
import { createResizeObserver } from "@solid-primitives/resize-observer";
import { debounce } from "@solid-primitives/scheduled";
import { GlobalWorkerOptions, type PDFDocumentProxy } from "pdfjs-dist";
import PdfWorkerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import { loadPdfDocument, renderPdfPage, generateThumbnail, generateThumbnailsBatch } from "./pdfHelpers";
import { logger } from "@/utils/logger";
import type { HashSourceInput } from "@/api/commands";
import { isTauri } from "@/utils/platform";

const log = logger.scope("PdfViewer");
const BROWSER_PDF_VIEW_MESSAGE =
  "PDF evidence viewing is available in the desktop app.";

// Set up PDF.js worker - bundled locally via Vite (no CDN needed)
GlobalWorkerOptions.workerSrc = PdfWorkerUrl;

/**
 * Hook encapsulating all PDF viewer state and logic:
 * loading, navigation, zoom, thumbnails, keyboard handling, and resize.
 */
export function usePdfViewer(
  getPath: () => string,
  getSource?: () => HashSourceInput | null | undefined,
  options?: Pick<PdfViewerProps, "focusPage" | "onPageChange" | "collapseThumbnails">,
) {
  const [loading, setLoading] = createSignal(true);
  const [error, setError] = createSignal<string | null>(null);
  const [numPages, setNumPages] = createSignal(0);
  const [currentPage, setCurrentPage] = createSignal(1);
  const [scale, setScale] = createSignal(1.0);
  const [pageRendering, setPageRendering] = createSignal(false);
  const [pdfDoc, setPdfDoc] = createSignal<PDFDocumentProxy | null>(null);
  const [showThumbnails, setShowThumbnails] = createSignal(!options?.collapseThumbnails);
  const [thumbnails, setThumbnails] = createSignal<string[]>([]);

  const [thumbnailStart, setThumbnailStart] = createSignal(1);
  const [ranged, setRanged] = createSignal(false);
  let request: ReturnType<typeof loadPdfDocument> | undefined;
  const closePdf = () => {
    const doc = untrack(pdfDoc);
    if (request?.cancel) request.cancel();
    else if (doc) void doc.destroy();
    request = undefined;
    setPdfDoc(null);
    setNumPages(0);
    setRanged(false);
    setThumbnailStart(1);
    setThumbnails([]);
  };

  let canvasRef: HTMLCanvasElement | undefined;
  let containerRef: HTMLDivElement | undefined;
  let renderTaskRef: { cancel: () => void } | null = null;
  let pendingRenderPage: number | null = null;
  const memory = useContext(ViewerContext);
  let activeKey="";
  const remember = () => {
    if(activeKey) memory?.put(activeKey,{page:currentPage(),zoom:scale()});
  };
  let loadGeneration = 0;
  let renderGeneration = 0;

  // ── Load PDF ──────────────────────────────────────────────────────────

  const loadPdf = async () => {
    const generation = ++loadGeneration;
    closePdf();
    activeKey="";
    const key=documentKey(getPath(),getSource?.());
    renderGeneration++;
    pendingRenderPage=null;
    setPageRendering(false);
    setLoading(true);
    setError(null);

    try {
      if (!isTauri) {
        throw new Error(BROWSER_PDF_VIEW_MESSAGE);
      }

      const current = loadPdfDocument(getPath(), getSource?.());
      request = current;
      current.onRangeError?.((reason) => {
        if (generation !== loadGeneration) return;
        loadGeneration++;
        renderGeneration++;
        closePdf();
        setPageRendering(false);
        setError(reason.message);
        setLoading(false);
      });
      const pdf = await current;
      if (generation !== loadGeneration) {
        if (!current.cancel) void pdf.destroy();
        return;
      }
      setRanged(current.isRanged?.() ?? false);
      setPdfDoc(pdf);
      setNumPages(pdf.numPages);
      activeKey=key;
      const saved=memory?.get(key);
      const page=Math.max(1,Math.min(options?.focusPage ?? saved?.page ?? 1,pdf.numPages));
      setCurrentPage(page);
      setScale(saved?.zoom??1);
      if (options?.focusPage && options.focusPage !== saved?.page) remember();
      // Mount the conditional canvas before requesting the initial page.
      setLoading(false);
      await Promise.resolve();
      if(generation!==loadGeneration)return;
      await renderPage(page, pdf, generation);
      if (!ranged() && showThumbnails() && generation === loadGeneration) void generateThumbnails(pdf, generation);
    } catch (e) {
      if (generation !== loadGeneration) return;
      log.error("Failed to load PDF:", e);
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      if (generation === loadGeneration) {
        setLoading(false);
      }
    }
  };

  // ── Render page ───────────────────────────────────────────────────────

  const renderPage = async (
    pageNum: number,
    pdf?: PDFDocumentProxy,
    generation = loadGeneration,
  ) => {
    if(generation!==loadGeneration)return;
    const doc = pdf || pdfDoc();
    if (!doc || !canvasRef) return;

    if (renderTaskRef) {
      try { renderTaskRef.cancel(); } catch { /* ignore */ }
      renderTaskRef = null;
    }

    if (pageRendering()) {
      pendingRenderPage = pageNum;
      return;
    }

    const renderToken = ++renderGeneration;
    setPageRendering(true);

    try {
      const page = await doc.getPage(pageNum);
      if (generation !== loadGeneration || renderToken !== renderGeneration) return;

      await new Promise<void>((resolve) => {
        if (containerRef && containerRef.clientWidth > 0) {
          resolve();
        } else {
          requestAnimationFrame(() => resolve());
        }
      });
      if (generation !== loadGeneration || renderToken !== renderGeneration) return;

      const containerWidth = containerRef?.clientWidth || 800;
      await renderPdfPage(page, canvasRef, containerWidth, scale());
    } catch (e) {
      if (e instanceof Error && e.message.includes("Rendering cancelled")) {
        // expected during rapid navigation
      } else {
        if (generation !== loadGeneration || renderToken !== renderGeneration) return;
        log.error("Failed to render page:", e);
        if (pendingRenderPage === null) {
          setError(`Could not display page ${pageNum}. ${e instanceof Error ? e.message : String(e)}`);
        }
      }
    } finally {
      if (generation === loadGeneration && renderToken === renderGeneration) {
        setPageRendering(false);
      }
      if (
        generation === loadGeneration &&
        renderToken === renderGeneration &&
        pendingRenderPage !== null
      ) {
        const nextPage = pendingRenderPage;
        pendingRenderPage = null;
        queueMicrotask(() => void renderPage(nextPage,doc,generation));
      }
    }
  };

  // ── Thumbnails ────────────────────────────────────────────────────────

  const generateThumbnails = async (pdf: PDFDocumentProxy, generation = loadGeneration) => {
    setThumbnails(new Array(pdf.numPages).fill(""));
    await generateThumbnailsBatch(pdf, 3, (startIndex, batchThumbs) => {
      if (generation !== loadGeneration) return;
      setThumbnails((prev) => {
        const updated = [...prev];
        batchThumbs.forEach((thumb, i) => {
          updated[startIndex + i] = thumb;
        });
        return updated;
      });
    });
  };

  // A range preview must never traverse every page just to fill its rail.
  // Show a moving group of five and stop as soon as that group is stale.
  createEffect(on([ranged, showThumbnails, currentPage, pdfDoc, loading], ([lazy, show, page, doc, busy]) => {
    if (!lazy || !show || !doc || busy) return;
    const start = Math.max(1, Math.min(page - 2, doc.numPages - 4));
    const count = Math.min(5, doc.numPages);
    let stale = false;
    onCleanup(() => { stale = true; });
    const previous = thumbnails();
    const offset = start - thumbnailStart();
    const nearby = Array.from({ length: count }, (_, i) => previous[offset + i] ?? "");
    setThumbnailStart(start);
    setThumbnails(nearby);
    void (async () => {
      for (let i = 0; i < count; i++) {
        if (nearby[i]) continue;
        const thumbnail = await generateThumbnail(doc, start + i);
        if (stale) return;
        setThumbnails(prev => prev.map((thumb, j) => i === j ? thumbnail : thumb));
      }
    })();
  }));

  // ── Navigation ────────────────────────────────────────────────────────

  const goToPage = (pageNum: number) => {
    if (!loading() && pageNum >= 1 && pageNum <= numPages()) {
      if (pageNum !== currentPage() && containerRef) containerRef.scrollTop = 0;
      setCurrentPage(pageNum);
      remember();
      renderPage(pageNum);
    }
  };
  const goToPrevPage = () => goToPage(currentPage() - 1);
  const goToNextPage = () => goToPage(currentPage() + 1);

  // ── Zoom ──────────────────────────────────────────────────────────────

  const zoomIn = () => {
    setScale(Math.min(scale() + 0.25, 3.0));
    remember();
    renderPage(currentPage());
  };

  const zoomOut = () => {
    setScale(Math.max(scale() - 0.25, 0.25));
    remember();
    renderPage(currentPage());
  };

  const fitToWidth = () => {
    setScale(1.0);
    remember();
    renderPage(currentPage());
  };

  // ── Keyboard ──────────────────────────────────────────────────────────

  const handleKeyDown = (e: KeyboardEvent) => {
    if (loading() || error() || e.defaultPrevented) return;
    if (e.target instanceof HTMLElement &&
        (e.target.isContentEditable || e.target.closest("input, textarea, select"))) return;
    switch (e.key) {
      case "ArrowLeft":
      case "PageUp":
        e.preventDefault();
        goToPrevPage();
        break;
      case "ArrowRight":
      case "PageDown":
        e.preventDefault();
        goToNextPage();
        break;
      case "+":
      case "=":
        if (e.ctrlKey || e.metaKey) { e.preventDefault(); zoomIn(); }
        break;
      case "-":
        if (e.ctrlKey || e.metaKey) { e.preventDefault(); zoomOut(); }
        break;
    }
  };

  // ── Lifecycle ─────────────────────────────────────────────────────────

  createEffect(() => {
    const path = getPath();
    const source = getSource?.();
    if (path || source) loadPdf();
  });

  // A page hit changes the canvas, never the document load dependency.
  createEffect(on(() => options?.focusPage, (page) => {
    if (page && page !== currentPage()) goToPage(page);
  }));

  createEffect(on([currentPage, loading, pdfDoc], ([page, busy, doc]) => {
    if (doc && !busy && !error()) options?.onPageChange?.(page);
  }));

  const debouncedRerender = debounce(() => {
    if (pdfDoc() && !loading()) renderPage(currentPage());
  }, 150);

  onMount(() => {
    if (containerRef) {
      createResizeObserver(containerRef, () => debouncedRerender());
    }
  });

  onCleanup(() => {
    loadGeneration++;
    renderGeneration++;
    if (renderTaskRef) {
      try { renderTaskRef.cancel(); } catch { /* ignore */ }
    }
    closePdf();
  });

  return {
    // State
    loading,
    error,
    numPages,
    currentPage,
    scale,
    pageRendering,
    pdfDoc,
    showThumbnails,
    thumbnails,
    thumbnailStart,
    ranged,
    // Actions
    handleKeyDown,
    loadPdf,
    goToPrevPage,
    goToNextPage,
    goToPage,
    zoomIn,
    zoomOut,
    fitToWidth,
    toggleThumbnails: () => {
      setShowThumbnails(!showThumbnails());
      const doc = pdfDoc();
      if (!ranged() && doc && showThumbnails() && !thumbnails().length && !loading()) {
        void generateThumbnails(doc, loadGeneration);
      }
    },
    // Refs (assign in component)
    setCanvasRef: (el: HTMLCanvasElement) => { canvasRef = el; },
    setContainerRef: (el: HTMLDivElement) => { containerRef = el; },
  };
}
