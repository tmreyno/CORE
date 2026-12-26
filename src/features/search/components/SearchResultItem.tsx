// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Component, createMemo, createSignal, createUniqueId, Show } from "solid-js";
import {
  HiOutlineFolder,
  HiOutlineDocument,
  HiOutlineBookmark,
  HiOutlineDocumentText,
  HiOutlineClock,
} from "@/shared/components/icons";
import { formatBytes, getBasename } from "@/utils";

import { coverageLabel } from "./EvidenceCoverage";
import type { SearchResult } from "../types";

interface SearchResultItemProps {
  result: SearchResult;
  isSelected: boolean;
  onSelect: () => void;
  onMouseEnter: () => void;
}

/** Map FTS source types to badge styling */
const SOURCE_BADGE: Record<string, { label: string; color: string }> = {
  annotations: { label: "Annotation", color: "bg-cyan-500/20 text-cyan-300" },
  artifacts: { label: "Artifact", color: "bg-emerald-500/20 text-emerald-300" },
  bookmarks: { label: "Bookmark", color: "bg-accent/20 text-accent" },
  notes: { label: "Note", color: "bg-info/20 text-info" },
  activity: { label: "Activity", color: "bg-warning/20 text-warning" },
  source_analysis: { label: "Analysis", color: "bg-violet-500/20 text-violet-300" },
};

/** Pick icon based on result source */
const ResultIcon: Component<{ result: SearchResult }> = (props) => {
  if (props.result.id.startsWith("fts:")) {
    const source = props.result.matchType || "";
    if (source === "annotations") return <HiOutlineDocumentText class="w-5 h-5 text-cyan-300" />;
    if (source === "artifacts") return <HiOutlineDocument class="w-5 h-5 text-emerald-300" />;
    if (source === "bookmarks") return <HiOutlineBookmark class="w-5 h-5 text-accent" />;
    if (source === "notes") return <HiOutlineDocumentText class="w-5 h-5 text-info" />;
    if (source === "activity") return <HiOutlineClock class="w-5 h-5 text-warning" />;
    if (source === "source_analysis") return <HiOutlineDocument class="w-5 h-5 text-violet-300" />;
    return <HiOutlineDocument class="w-5 h-5 text-txt-secondary" />;
  }
  if (props.result.isDir) return <HiOutlineFolder class="w-5 h-5 text-amber-400" />;
  return <HiOutlineDocument class="w-5 h-5 text-txt-secondary" />;
};

// Tantivy escapes evidence text before adding highlight tags. Split first so
// an escaped tag from the source stays literal, even when copying the excerpt.
function snippetParts(value: string) {
  return value.split(/<(?:b|mark)>([\s\S]*?)<\/(?:b|mark)>/g).map((text) =>
    text
      .replace(/&lt;/g, "<")
      .replace(/&gt;/g, ">")
      .replace(/&quot;/g, '"')
      .replace(/&#x27;|&#39;/g, "'")
      .replace(/&amp;/g, "&"),
  );
}

const highlight = (text: string, i: number) =>
  i % 2 ? <mark class="rounded-sm bg-accent/30 text-accent">{text}</mark> : text;

function IndexedExcerpt(props: { result: SearchResult; onOpen: () => void }) {
  const id = createUniqueId();
  const [expanded, setExpanded] = createSignal(false);
  const [message, setMessage] = createSignal("");
  const parts = createMemo(() => snippetParts(props.result.matchContext ?? ""));
  async function copy() {
    try {
      await navigator.clipboard.writeText(parts().join(""));
      setMessage("Excerpt copied");
    } catch {
      setMessage("Select the text below and copy it manually.");
    }
  }

  return (
    <div class="pl-12 pr-4 pb-2.5 text-xs">
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-accent">
        <button
          type="button"
          class="hover:underline"
          aria-expanded={expanded()}
          aria-controls={id}
          aria-label={`${expanded() ? "Hide" : "Show"} indexed excerpt for ${props.result.name}`}
          onClick={() => {
            setMessage("");
            setExpanded(!expanded());
          }}
        >
          {expanded() ? "Hide indexed excerpt" : "Show indexed excerpt"}
        </button>
        <Show when={expanded()}>
          <button type="button" class="hover:underline" onClick={copy}>
            Copy excerpt
          </button>
          <button type="button" class="hover:underline" onClick={props.onOpen}>
            Open original
          </button>
          <span role="status" class="text-txt-secondary">
            {message()}
          </span>
        </Show>
      </div>
      <Show when={expanded()}>
        <p class="mt-1 text-txt-muted">
          Limited indexed text.{" "}
          {props.result.coverage === "ocr" ? "OCR can misread characters." : "Verify against the original."}
        </p>
      </Show>
      <div
        id={id}
        tabIndex={expanded() ? 0 : undefined}
        class={`mt-1 break-words ${
          expanded()
            ? "max-h-48 overflow-auto whitespace-pre-wrap select-text rounded bg-bg-secondary p-2 text-txt"
            : "line-clamp-2 text-txt-secondary"
        }`}
      >
        {parts().map(highlight)}
      </div>
    </div>
  );
}

export const SearchResultItem: Component<SearchResultItemProps> = (props) => {
  const isFts = () => props.result.id.startsWith("fts:");
  const sourceBadge = () => SOURCE_BADGE[props.result.matchType || ""] ?? null;
  const isTextHit = () =>
    !isFts() &&
    props.result.containerPath &&
    !props.result.isDir &&
    (props.result.matchType === "content" || props.result.matchType === "artifact");
  // A coverage group can show a sample without labeling it a keyword hit.
  const hasExcerpt = () =>
    (isTextHit() || props.result.matchType === "preview") && props.result.matchContext?.trim();

  return (
    <div
      class={`flex-1 min-w-0 transition-colors ${props.isSelected ? "bg-accent/20" : "hover:bg-bg-panel"}`}
      onMouseEnter={props.onMouseEnter}
    >
      <button
        type="button"
        class={`w-full flex items-center gap-3 px-4 pt-2.5 text-left ${hasExcerpt() ? "pb-1" : "pb-2.5"}`}
        onClick={props.onSelect}
      >
        <span class="shrink-0">
          <ResultIcon result={props.result} />
        </span>
        <div class="flex-1 min-w-0">
          {/* FTS cross-entity result */}
          <Show when={isFts()}>
            <div class="flex items-center gap-1.5 mb-0.5">
              <Show when={sourceBadge()}>
                {(badge) => (
                  <span class={`px-1.5 py-0.5 rounded text-2xs font-medium uppercase ${badge().color}`}>
                    {badge().label}
                  </span>
                )}
              </Show>
            </div>
            <div class="text-sm text-txt truncate [&>mark]:bg-accent/30 [&>mark]:text-accent [&>mark]:rounded-sm [&>mark]:px-0.5">
              {/* FTS5 returns raw record text. Render only its match delimiters. */}
              {(props.result.matchContext || props.result.name)
                .split(/<mark>([\s\S]*?)<\/mark>/g)
                .map((text, i) => (i % 2 ? <mark>{text}</mark> : text))}
            </div>
            <div class="text-xs text-txt-muted truncate mt-0.5">{props.result.path}</div>
          </Show>

          {/* Container entry result */}
          <Show when={!isFts() && props.result.containerPath}>
            <div class="text-sm text-txt truncate">{props.result.name}</div>
            <div class="text-xs text-accent truncate flex items-center gap-1">
              <span class="px-1 py-0.5 bg-accent/20 rounded text-2xs uppercase">
                {props.result.containerType || "container"}
              </span>
              <span class="truncate max-w-[48%]" title={props.result.containerPath}>
                {getBasename(props.result.containerPath ?? "")}
              </span>
              <span class="text-txt-muted">→</span>
              <span class="truncate text-txt-secondary" title={props.result.path}>
                {props.result.path}
              </span>
            </div>
            <Show when={props.result.coverage && !props.result.isDir}>
              <span class="text-2xs text-txt-muted">
                Text coverage · {coverageLabel(props.result.coverage!)}
                {props.result.matchType === "artifact" ? " · Artifact metadata match" : ""}
              </span>
            </Show>
            <Show when={isTextHit() && !hasExcerpt()}>
              <div class="text-xs text-txt-muted">Excerpt unavailable for this match</div>
            </Show>
          </Show>

          {/* Regular file result */}
          <Show when={!isFts() && !props.result.containerPath}>
            <div class="text-sm text-txt truncate">{props.result.name}</div>
            <div class="text-xs text-txt-muted truncate">{props.result.path}</div>
            <Show when={props.result.matchContext}>
              <div class="text-xs text-txt-secondary mt-1 line-clamp-2">
                {snippetParts(props.result.matchContext ?? "").map(highlight)}
              </div>
            </Show>
          </Show>
        </div>
        <Show when={!isFts()}>
          <span class="file-size shrink-0">{formatBytes(props.result.size)}</span>
        </Show>
      </button>
      <Show when={hasExcerpt()}>
        <IndexedExcerpt result={props.result} onOpen={props.onSelect} />
      </Show>
    </div>
  );
};
