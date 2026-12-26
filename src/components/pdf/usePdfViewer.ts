import { useContext } from "solid-js";
import { ViewerContext,documentKey } from "../investigation/viewerMemory";
// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal, createEffect, onCleanup, onMount } from "solid-js";
import { createResizeObserver } from "@solid-primitives/resize-observer";
import { debounce } from "@solid-primitives/scheduled";
import { makeEventListener } from "@solid-primitives/event-listener";
import { GlobalWorkerOptions, type PDFDocumentProxy } from "pdfjs-dist";
import PdfWorkerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import { loadPdfDocument, renderPdfPage, generateThumbnailsBatch } from "./pdfHelpers";
import { logger } from "../../utils/logger";
import type { HashSourceInput } from "../../api/commands";
import { isTauri } from "../../utils/platform";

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
  getSource?: () => HashSourceInput | null | undefined
) {
  const [loading, setLoading] = createSignal(true);
  const [error, setError] = createSignal<string | null>(null);
  const [numPages, setNumPages] = createSignal(0);
  const [currentPage, setCurrentPage] = createSignal(1);
  const [scale, setScale] = createSignal(1.0);
  const [pageRendering, setPageRendering] = createSignal(false);
  const [pdfDoc, setPdfDoc] = createSignal<PDFDocumentProxy | null>(null);
  const [showThumbnails, setShowThumbnails] = createSignal(true);
  const [thumbnails, setThumbnails] = createSignal<string[]>([]);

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
    activeKey="";
    const key=documentKey(getPath(),getSource?.());
    renderGeneration++;
    pendingRenderPage=null;
    setPageRendering(false);
    setLoading(true);
    setError(null);
    setThumbnails([]);

    try {
      if (!isTauri) {
        throw new Error(BROWSER_PDF_VIEW_MESSAGE);
      }

      const pdf = await loadPdfDocument(getPath(), getSource?.());
      if (generation !== loadGeneration) {
        pdf.destroy();
        return;
      }
      setPdfDoc(pdf);
      setNumPages(pdf.numPages);
      activeKey=key;
      const saved=memory?.get(key);
      const page=Math.max(1,Math.min(saved?.page??1,pdf.numPages));
      setCurrentPage(page);
      setScale(saved?.zoom??1);
      // Mount the conditional canvas before requesting the initial page.
      setLoading(false);
      await Promise.resolve();
      if(generation!==loadGeneration)return;
      await renderPage(page, pdf, generation);
      void generateThumbnails(pdf, generation);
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
        log.error("Failed to render page:", e);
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

  // ── Navigation ────────────────────────────────────────────────────────

  const goToPrevPage = () => {
    if (currentPage() > 1) {
      const p = currentPage() - 1;
      setCurrentPage(p);
    remember();
      renderPage(p);
    }
  };

  const goToNextPage = () => {
    if (currentPage() < numPages()) {
      const p = currentPage() + 1;
      setCurrentPage(p);
    remember();
      renderPage(p);
    }
  };

  const goToPage = (pageNum: number) => {
    if (pageNum >= 1 && pageNum <= numPages()) {
      setCurrentPage(pageNum);
    remember();
      renderPage(pageNum);
    }
  };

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

  const debouncedRerender = debounce(() => {
    if (pdfDoc() && !loading()) renderPage(currentPage());
  }, 150);

  onMount(() => {
    makeEventListener(window, "keydown", handleKeyDown);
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
    const doc = pdfDoc();
    if (doc) doc.destroy();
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
    // Actions
    loadPdf,
    goToPrevPage,
    goToNextPage,
    goToPage,
    zoomIn,
    zoomOut,
    fitToWidth,
    toggleThumbnails: () => setShowThumbnails(!showThumbnails()),
    // Refs (assign in component)
    setCanvasRef: (el: HTMLCanvasElement) => { canvasRef = el; },
    setContainerRef: (el: HTMLDivElement) => { containerRef = el; },
  };
}
