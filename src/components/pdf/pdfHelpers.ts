// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { getDocument, PDFDataRangeTransport, type PDFDocumentProxy, type PDFPageProxy } from "pdfjs-dist";
import { invoke } from "@tauri-apps/api/core";
import { logger } from "../../utils/logger";
import type { HashSourceInput, ViewerBinaryBase64Chunk, ViewerBinaryInfo } from "../../api/commands";
const log = logger.scope("PdfHelpers");

const MIB = 1024 * 1024;
const RANGE_THRESHOLD = 10 * MIB;
// PDF.js 4.x reserves a length-sized typed array inside the worker, even
// with automatic fetching disabled. Keep an explicit upper bound.
const MAX_RANGE_PDF = 1024 * MIB;
const DEFAULT_MAX_INLINE_PDF_BYTES = 100 * MIB;

async function readPdfBytes(
  path: string, source: HashSourceInput | null | undefined, length: number,
  begin: number, end: number, ranged: boolean, signal: AbortSignal,
): Promise<Uint8Array> {
  if (!Number.isSafeInteger(begin) || !Number.isSafeInteger(end) ||
      begin < 0 || begin >= end || end > length) {
    throw new Error("PDF reader requested an invalid range.");
  }
  // PDF.js may combine adjacent chunks into one request and expects a
  // single response for it. Refuse an unbounded repair/full-file request.
  if (ranged && end - begin > 32 * MIB) {
    throw new Error("This PDF needs a contiguous read larger than 32 MiB. Export it for full review.");
  }
  const bytes = new Uint8Array(end - begin);
  for (let offset = begin; offset < end;) {
    signal.throwIfAborted();
    const size = Math.min(ranged ? MIB : 4 * MIB, end - offset);
    const chunk = source
      ? await invoke<ViewerBinaryBase64Chunk>("viewer_read_binary_source_base64_chunk", { source, offset, size })
      : await invoke<ViewerBinaryBase64Chunk>("viewer_read_binary_base64_chunk", { path, offset, size });
    signal.throwIfAborted();
    if (chunk.offset !== offset || chunk.totalSize !== length || chunk.bytesRead !== size ||
        chunk.eof !== (offset + size === length)) {
      throw new Error(`Incomplete or inconsistent PDF data at byte ${offset}. Check the image segments and retry.`);
    }
    const binary = atob(chunk.data);
    if (binary.length !== size) throw new Error(`PDF chunk size mismatch at byte ${offset}.`);
    for (let i = 0; i < size; i++) bytes[offset - begin + i] = binary.charCodeAt(i);
    offset += size;
  }
  return bytes;
}

/** The request remains active for late page loads until the viewer closes. */
export function loadPdfDocument(path: string, source?: HashSourceInput | null) {
  const controller = new AbortController();
  const { signal } = controller;
  let task: ReturnType<typeof getDocument> | undefined;
  let onError: ((error: Error) => void) | undefined;
  let ranged = false;
  const stop = (error?: Error) => {
    if (signal.aborted) return;
    controller.abort(error);
    if (task) void task.destroy().catch(e => log.warn("PDF cleanup failed", e));
  };
  const failure = new Promise<never>((_, reject) => {
    signal.addEventListener("abort", () => reject(signal.reason), { once: true });
  });

  const start = async () => {
    const info = source
      ? await invoke<ViewerBinaryInfo>("viewer_get_binary_info_source", { source })
      : await invoke<ViewerBinaryInfo>("viewer_get_binary_info", { path });
    signal.throwIfAborted();
    const length = info.size;
    if (!Number.isSafeInteger(length) || length <= 0) throw new Error("Empty or invalid PDF length.");
    if (source?.entryPath && source.containerPath && !source.nestedArchivePath &&
        !source.path && info.supportsRangeReads && length > RANGE_THRESHOLD &&
        /^(?:ad1|e01|ex01|raw|dd|img)$/i.test(source.containerType ?? "")) {
      if (length > MAX_RANGE_PDF) throw new Error("PDF exceeds the 1 GiB range preview limit. Export it for full review.");
      ranged = true;
      const range = new PDFDataRangeTransport(length, null);
      range.requestDataRange = (begin, end) => {
        if (signal.aborted) return;
        void readPdfBytes(path, source, length, begin, end, true, signal)
          .then(bytes => { if (!signal.aborted) range.onDataRange(begin, bytes); })
          .catch(reason => {
            if (signal.aborted) return;
            const error = new Error(`Could not read PDF at byte ${begin}. ${reason instanceof Error ? reason.message : String(reason)}`);
            // The public range transport has no reject callback. Reject the
            // initial load ourselves and also notify an already mounted view.
            stop(error);
            onError?.(error);
          });
      };
      range.abort = () => controller.abort();
      task = getDocument({ range, length, rangeChunkSize: 256 * 1024, disableAutoFetch: true, disableStream: true });
    } else {
      const maxInline = info.maxInlineBytes ?? DEFAULT_MAX_INLINE_PDF_BYTES;
      if (length > maxInline) {
        throw new Error(`PDF is too large for inline preview (${length} bytes > ${maxInline} bytes). Use export or extraction instead.`);
      }
      const data = await readPdfBytes(path, source, length, 0, length, false, signal);
      signal.throwIfAborted();
      task = getDocument({ data });
    }
    return task.promise;
  };
  const promise = Promise.race([start(), failure]).catch(error => {
    stop();
    throw error;
  });
  return Object.assign(promise, {
    cancel: () => stop(),
    isRanged: () => ranged,
    onRangeError: (listener: (error: Error) => void) => { onError = listener; },
  });
}

/**
 * Render a PDF page to a canvas with proper scaling and high DPI support
 */
export async function renderPdfPage(
  page: PDFPageProxy,
  canvas: HTMLCanvasElement,
  containerWidth: number,
  scale: number
): Promise<void> {
  // Calculate scale to fit container width
  const viewport = page.getViewport({ scale: 1 });
  // The measured scroller already excludes the optional thumbnail rail.
  // Reserve the two 16px gutters and allow wide pages to fit narrow panes.
  const fitScale = Math.max(1, containerWidth - 32) / viewport.width;
  const actualScale = scale * fitScale;
  
  const scaledViewport = page.getViewport({ scale: actualScale });

  // Set canvas dimensions with device pixel ratio for crisp rendering
  const pixelRatio = window.devicePixelRatio || 1;
  const canvasWidth = Math.floor(scaledViewport.width * pixelRatio);
  const canvasHeight = Math.floor(scaledViewport.height * pixelRatio);
  
  canvas.width = canvasWidth;
  canvas.height = canvasHeight;
  canvas.style.width = `${Math.floor(scaledViewport.width)}px`;
  canvas.style.height = `${Math.floor(scaledViewport.height)}px`;

  const context = canvas.getContext("2d");
  if (!context) {
    throw new Error("Failed to get canvas 2d context");
  }

  // Scale context for high DPI displays
  context.setTransform(pixelRatio, 0, 0, pixelRatio, 0, 0);

  // Clear canvas before render
  context.fillStyle = "white";
  context.fillRect(0, 0, scaledViewport.width, scaledViewport.height);

  // Render PDF page
  const renderContext = {
    canvasContext: context,
    viewport: scaledViewport,
  };

  await page.render(renderContext).promise;
}

/**
 * Generate a thumbnail for a single PDF page
 */
export async function generateThumbnail(
  pdf: PDFDocumentProxy,
  pageNum: number,
  thumbScale: number = 0.15
): Promise<string> {
  try {
    const page = await pdf.getPage(pageNum);
    const viewport = page.getViewport({ scale: thumbScale });
    
    const canvas = document.createElement("canvas");
    canvas.width = viewport.width;
    canvas.height = viewport.height;
    
    const context = canvas.getContext("2d");
    if (!context) {
      return "";
    }

    await page.render({
      canvasContext: context,
      viewport: viewport,
    }).promise;
    
    return canvas.toDataURL("image/jpeg", 0.6);
  } catch (e) {
    log.error(`Failed to generate thumbnail for page ${pageNum}:`, e);
    return "";
  }
}

/**
 * Generate thumbnails for all pages in batches to avoid blocking
 */
export async function generateThumbnailsBatch(
  pdf: PDFDocumentProxy,
  batchSize: number = 3,
  onBatchComplete?: (startIndex: number, thumbnails: string[]) => void
): Promise<string[]> {
  const thumbScale = 0.15;
  const allThumbnails: string[] = new Array(pdf.numPages).fill("");

  for (let batch = 0; batch < pdf.numPages; batch += batchSize) {
    const batchEnd = Math.min(batch + batchSize, pdf.numPages);
    const batchPromises: Promise<{ index: number; dataUrl: string }>[] = [];
    
    for (let i = batch; i < batchEnd; i++) {
      batchPromises.push(
        (async () => {
          const dataUrl = await generateThumbnail(pdf, i + 1, thumbScale);
          return { index: i, dataUrl };
        })()
      );
    }
    
    // Wait for batch to complete
    const results = await Promise.all(batchPromises);
    
    // Update thumbnails
    for (const result of results) {
      allThumbnails[result.index] = result.dataUrl;
    }
    
    // Notify callback with batch results
    if (onBatchComplete) {
      const batchThumbs = results.map(r => r.dataUrl);
      onBatchComplete(batch, batchThumbs);
    }
    
    // Yield to main thread between batches
    await new Promise((resolve) => setTimeout(resolve, 10));
  }

  return allThumbnails;
}
