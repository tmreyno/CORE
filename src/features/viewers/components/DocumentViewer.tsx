import { documentKey, useDocumentPosition } from "@/features/workspace/components/investigation/viewerMemory";
// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * Document Viewer Component - Unified viewer for PDF, DOCX, HTML, Markdown
 * 
 * Uses Rust backend to render documents to HTML, eliminating the need
 * for JavaScript libraries like PDF.js for basic viewing.
 * 
 * Features:
 * - Unified interface for multiple document formats
 * - Metadata display
 * - Search within document
 * - Print support via HTML rendering
 * - Zoom controls
 */

import { createSignal, createEffect, createMemo, Show } from "solid-js";
import { commands, type HashSourceInput } from "@/api/commands";
import { formatBytes, getBasename } from "@/utils";
import { HiOutlineExclamationTriangle } from "@/shared/components/icons";
import { CoreSpinner } from "@core-suite/icons";
import { formatDate } from "@/utils/metadata";
import { logger } from '@/utils/logger';
import type { DocumentMetadataSection } from "@/types/viewerMetadata";
const log = logger.scope('DocumentViewer');
import { DocumentToolbar } from "./document/DocumentToolbar";
import { DocumentMetadataPanel } from "./document/DocumentMetadataPanel";
import { getFormatIcon, performSearch, printDocument, downloadHtml } from "./document/documentHelpers";
import { isTauri } from "@/utils/platform";

// ============================================================================
// Types
// ============================================================================

interface DocumentViewerProps {
  /** Path to the document file */
  path: string;
  /** Optional evidence source for documents inside containers */
  source?: HashSourceInput | null;
  /** Optional class name */
  class?: string;
  /** Whether to show metadata panel */
  showMetadata?: boolean;
  /** Callback to emit metadata section for right panel */
  onMetadata?: (section: DocumentMetadataSection) => void;
}

interface DocumentMetadata {
  format: string;
  title: string | null;
  author: string | null;
  subject: string | null;
  keywords: string[];
  page_count: number;
  file_size: number;
  created: string | null;
  modified: string | null;
  producer: string | null;
  creator: string | null;
  encrypted: boolean;
  word_count: number | null;
}

interface DocumentContentDto {
  format: string;
  title: string | null;
  author: string | null;
  page_count: number;
  file_size: number;
  text: string;
  html: string;
}

interface DocumentResponse {
  success: boolean;
  content: DocumentContentDto | null;
  error: string | null;
}

interface MetadataResponse {
  success: boolean;
  metadata: DocumentMetadata | null;
  error: string | null;
}

// ============================================================================
// Utility Functions
// ============================================================================

// ============================================================================
// Component
// ============================================================================

export function DocumentViewer(props: DocumentViewerProps) {
  const [loading, setLoading] = createSignal(true);
  const [error, setError] = createSignal<string | null>(null);
  const [content, setContent] = createSignal<DocumentContentDto | null>(null);
  const [metadata, setMetadata] = createSignal<DocumentMetadata | null>(null);
  const [scale, setScale] = createSignal(1.0);
  const [showMetadataPanel, setShowMetadataPanel] = createSignal(false);
  const [searchQuery, setSearchQuery] = createSignal("");
  const [searchHighlights, setSearchHighlights] = createSignal(0);

  let contentRef: HTMLDivElement | undefined;
  let loadGeneration = 0;

  // Memoized computed values
  const filename = createMemo(() => getBasename(props.path) || props.path);
  const documentFormat = createMemo(() => content()?.format?.toLowerCase() || 'unknown');
  const formatIcon = createMemo(() => getFormatIcon(documentFormat()));
  const documentTitle = createMemo(() => content()?.title || filename());
  const pageCount = createMemo(() => content()?.page_count ?? metadata()?.page_count ?? 0);
  const fileSize = createMemo(() => content()?.file_size ?? metadata()?.file_size ?? 0);
  // Avoid expanding a multi-megabyte plain text preview into tens of
  // thousands of individual paragraphs in WebKit's accessibility tree.
  const largeText = createMemo(() => {
    const doc = content();
    return doc && documentFormat() === "text" && doc.text.length > 65536 ? doc.text : null;
  });
  const htmlContent = createMemo(() => content()?.html || '');
  const hasMetadata = createMemo(() => metadata() !== null);
  const zoomPercent = createMemo(() => Math.round(scale() * 100));

  // Memoized metadata display values
  const metadataDisplay = createMemo(() => {
    const meta = metadata();
    if (!meta) return null;
    return {
      title: meta.title,
      author: meta.author,
      subject: meta.subject,
      format: meta.format,
      creator: meta.creator,
      producer: meta.producer,
      keywords: meta.keywords || [],
      wordCount: meta.word_count?.toLocaleString() ?? null,
      encrypted: meta.encrypted,
      createdDate: meta.created ? formatDate(meta.created) : null,
      modifiedDate: meta.modified ? formatDate(meta.modified) : null,
    };
  });

  // Memoized file size display
  const fileSizeDisplay = createMemo(() => formatBytes(fileSize()));

  // Load document
  const loadDocument = async () => {
    const gen = ++loadGeneration;
    log.debug("Loading document:", props.path);
    setLoading(true);
    setError(null);
    setSearchQuery("");
    setSearchHighlights(0);

    try {
      if (!isTauri) {
        throw new Error("Document evidence viewing is available in the desktop app.");
      }

      // Load content and metadata in parallel
      const [contentResult, metadataResult] = props.source
        ? await Promise.all([
            commands.document.readSource<DocumentResponse>(props.source),
            commands.document.getMetadataSource<MetadataResponse>(props.source),
          ])
        : await Promise.all([
            commands.document.read<DocumentResponse>(props.path),
            commands.document.getMetadata<MetadataResponse>(props.path),
          ]);

      // Guard: discard results if a newer load has been triggered
      if (gen !== loadGeneration) return;

      log.debug("Content result:", contentResult);
      
      if (!contentResult.success || !contentResult.content) {
        throw new Error(contentResult.error || "Failed to load document");
      }

      setContent(contentResult.content);
      log.debug("HTML length:", contentResult.content.html?.length);
      
      if (metadataResult.success && metadataResult.metadata) {
        setMetadata(metadataResult.metadata);
      }
    } catch (e) {
      if (gen !== loadGeneration) return;
      log.error("Failed to load document:", e);
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      if (gen === loadGeneration) {
        setLoading(false);
      }
    }
  };

  // Effect to load document when path changes
  createEffect(() => {
    if (props.path) {
      void props.source;
      loadDocument();
    }
  });

  // Zoom controls
  const positionRef=useDocumentPosition(()=>documentKey(props.path,props.source),()=>!loading()&&!error()&&!!content(),scale,setScale);
  const zoomIn = () => setScale((s) => Math.min(s + 0.25, 3.0));
  const zoomOut = () => setScale((s) => Math.max(s - 0.25, 0.5));
  const resetZoom = () => setScale(1.0);

  // Emit metadata section when document metadata loads
  createEffect(() => {
    const meta = metadata();
    const doc = content();
    if ((!meta && !doc) || !props.onMetadata) return;
    const section: DocumentMetadataSection = {
      kind: "document",
      format: meta?.format || doc?.format || "Unknown",
      title: meta?.title || doc?.title || undefined,
      author: meta?.author || doc?.author || undefined,
      creator: meta?.creator || undefined,
      producer: meta?.producer || undefined,
      creationDate: meta?.created || undefined,
      modificationDate: meta?.modified || undefined,
      pageCount: doc?.page_count || meta?.page_count || undefined,
      wordCount: meta?.word_count || undefined,
      encrypted: meta?.encrypted,
      keywords: meta?.keywords?.length ? meta.keywords : undefined,
    };
    props.onMetadata(section);
  });

  // Search within rendered HTML
  const handleSearch = () => {
    const count = performSearch(contentRef, searchQuery());
    setSearchHighlights(count);
  };

  // Print and download handlers
  const handlePrint = () => printDocument(content()?.html);
  const handleDownload = () => downloadHtml(content()?.html, content()?.title || "document");

  return (
    <div class={`document-viewer flex flex-col h-full ${props.class || ""}`}>
      {/* Toolbar */}
      <DocumentToolbar
        formatIcon={formatIcon()}
        documentFormat={documentFormat()}
        searchQuery={searchQuery()}
        searchHighlights={searchHighlights()}
        onSearchQueryChange={setSearchQuery}
        onSearchSubmit={handleSearch}
        zoomPercent={zoomPercent()}
        onZoomIn={zoomIn}
        onZoomOut={zoomOut}
        onResetZoom={resetZoom}
        showMetadataPanel={showMetadataPanel()}
        onToggleMetadata={() => setShowMetadataPanel(!showMetadataPanel())}
        onPrint={handlePrint}
        onDownload={handleDownload}
      />

      {/* Main content area */}
      <div class="flex-1 flex overflow-hidden">
        {/* Document content */}
        <div ref={positionRef} class="flex-1 overflow-auto bg-bg">
          <Show
            when={!loading()}
            fallback={
              <div class="flex items-center justify-center h-full">
                <div class="flex flex-col items-center gap-2">
                  <CoreSpinner size={32} />
                  <span class="text-txt-muted">Loading document...</span>
                </div>
              </div>
            }
          >
            <Show
              when={!error()}
              fallback={
                <div class="flex items-center justify-center h-full">
                  <div class="flex flex-col items-center gap-2 text-error">
                    <HiOutlineExclamationTriangle class="w-12 h-12" />
                    <span class="font-medium">Failed to load document</span>
                    <span class="text-sm text-txt-muted">{error()}</span>
                    <button
                      onClick={loadDocument}
                      class="btn-sm-primary mt-2"
                    >
                      Retry
                    </button>
                  </div>
                </div>
              }
            >
              <Show when={largeText()} fallback={
                <div
                  ref={contentRef}
                  class="document-content h-full"
                  style={{ zoom: `${scale()}` }}
                  innerHTML={htmlContent() || "<p>No content</p>"}
                />
              } keyed>
                {(text) => (
                  <div ref={contentRef} class="document-content p-4 whitespace-pre-wrap break-words"
                    style={{ zoom: `${scale()}` }}>{text}</div>
                )}
              </Show>
            </Show>
          </Show>
        </div>

        {/* Metadata panel */}
        <Show when={showMetadataPanel() && hasMetadata()}>
          <DocumentMetadataPanel
            metadataDisplay={metadataDisplay()}
            documentTitle={documentTitle()}
            fileSizeDisplay={fileSizeDisplay()}
            pageCount={pageCount()}
          />
        </Show>
      </div>
    </div>
  );
}
