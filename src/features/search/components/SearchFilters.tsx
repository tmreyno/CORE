// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Component, type Accessor } from "solid-js";
import type { SearchFilter } from "../types";

interface SearchFiltersProps {
  filters: Accessor<SearchFilter>;
  updateFilter: <K extends keyof SearchFilter>(
    key: K,
    value: SearchFilter[K],
  ) => void;
  resetFilters: () => void;
}

export const SearchFilters: Component<SearchFiltersProps> = (props) => {
  const mode = () =>
    props.filters().useRegex
      ? "regex"
      : (props.filters().matchMode ??
        (props.filters().caseSensitive || props.filters().contentOnly
          ? "substring"
          : "standard"));
  return (
    <div class="px-5 py-3 border-b border-border/50 bg-bg-secondary/30">
      <div class="flex flex-wrap items-center gap-4 text-sm">
        {/* File Types */}
        <div class="flex items-center gap-2">
          <label class="text-txt-secondary">Extension</label>
          <select
            class="w-full px-2 py-1 text-xs bg-bg-tertiary border border-border rounded text-txt-primary placeholder:text-txt-muted focus:outline-none focus:ring-1 focus:ring-accent"
            value={props.filters().fileTypes?.[0] ?? ""}
            onChange={(e) => {
              const val = e.currentTarget.value;
              props.updateFilter("fileTypes", val ? [val] : undefined);
            }}
          >
            <option value="">All</option>
            <option value=".E01">E01</option>
            <option value=".ad1">AD1</option>
            <option value=".zip">ZIP</option>
            <option value=".db">Database</option>
            <option value=".txt">TXT</option>
            <option value=".pdf">PDF</option>
            <option value=".docx">DOCX</option>
            <option value=".xlsx">XLSX</option>
            <option value=".pptx">PPTX</option>
            <option value=".eml">EML</option>
            <option value=".rtf">RTF</option>
            <option value=".log">LOG</option>
            <option value=".json">JSON</option>
            <option value=".xml">XML</option>
          </select>
        </div>

        <label class="flex items-center gap-2">
          Evidence match
          <select
            aria-label="Evidence match"
            class="bg-bg-tertiary text-xs p-1 rounded"
            value={mode()}
            onChange={(e) => {
              const value = e.currentTarget.value as SearchFilter["matchMode"];
              props.updateFilter("useRegex", false);
              props.updateFilter("matchMode", value);
              if (value === "standard") {
                props.updateFilter("contentOnly", false);
                props.updateFilter("caseSensitive", false);
              }
            }}
          >
            <option value="standard">
              Standard · fuzzy filenames and Boolean
            </option>
            <option value="wholeWord">Whole word</option>
            <option value="substring">Literal substring</option>
            <option value="phrase">Phrase</option>
            <option value="wildcard">Wildcard (* and ?)</option>
            <option value="regex">Regular expression</option>
          </select>
        </label>
        <select
          aria-label="Evidence fields"
          class="bg-bg-tertiary text-xs p-1 rounded"
          value={
            props.filters().contentOnly
              ? "content"
              : props.filters().searchContent === false
                ? "names"
                : "both"
          }
          onChange={(e) => {
            const fields = e.currentTarget.value;
            props.updateFilter("contentOnly", fields === "content");
            props.updateFilter("searchContent", fields !== "names");
          }}
        >
          <option value="both">
            {mode() === "standard"
              ? "Names, paths, metadata and text"
              : "Names, paths and text"}
          </option>
          <option value="names">Names and paths</option>
          <option value="content" disabled={mode() === "standard"}>
            Extracted text only
          </option>
        </select>
        <label class="flex items-center gap-1.5 cursor-pointer">
          <input
            type="checkbox"
            class="accent-accent"
            disabled={mode() === "standard"}
            checked={props.filters().caseSensitive ?? false}
            onChange={(e) =>
              props.updateFilter("caseSensitive", e.currentTarget.checked)
            }
          />
          Case sensitive
        </label>
        {/* Include Dirs */}
        <label class="flex items-center gap-1.5 cursor-pointer">
          <input
            type="checkbox"
            class="accent-accent"
            checked={props.filters().includeDirs ?? false}
            onChange={(e) =>
              props.updateFilter("includeDirs", e.currentTarget.checked)
            }
          />
          <span class="text-txt-tertiary">Include folders</span>
        </label>

        {/* Reset */}
        <button
          class="text-xs text-accent hover:text-accent-hover"
          onClick={props.resetFilters}
        >
          Reset filters
        </button>
      </div>
      <p class="text-xs text-txt-muted mt-2">
        {mode() === "standard"
          ? "Standard searches tokens shorter than 40 UTF-8 bytes. Use literal substring for longer terms or case-sensitive text."
          : "This mode searches indexed evidence. Each hit represents one matching entry. Text coverage depends on the extractor."}
      </p>
    </div>
  );
};
