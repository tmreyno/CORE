// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { Component } from "solid-js";
import { Kbd } from "@/shared/components/ui/Kbd";

export const SearchContent: Component = () => (
  <div class="space-y-4">
    <p class="text-txt-secondary leading-relaxed">
      Search across evidence files and their contents. Open the search panel with <Kbd keys="Cmd+F" muted />.
    </p>

    <div class="space-y-2">
      <div class="p-3 bg-bg-secondary rounded-lg border border-border/50">
        <div class="font-medium text-txt text-sm">File Name Search</div>
        <p class="text-xs text-txt-muted mt-1">
          Search by filename across all loaded evidence containers. Supports partial matches and extension filtering.
          Click any result to navigate directly to that file in the evidence tree and open it in the center pane.
        </p>
      </div>
      <div class="p-3 bg-bg-secondary rounded-lg border border-border/50">
        <div class="font-medium text-txt text-sm">Evidence contents and coverage</div>
        <p class="text-xs text-txt-muted mt-1">
          Choose <strong>Index file contents</strong> to include supported files. Open <strong>Coverage</strong> to see
          searchable Office and Outlook fields, Windows artifacts, OCR samples and read failures. Choose a group to inspect
          those entries across the project. <strong>Restore search</strong> returns to your previous scope and filters.
        </p>
        <p class="text-xs text-txt-muted mt-1">
          OCR runs locally on supported Macs. It can misread text, especially handwriting. Check every excerpt against
          the original. Missing segments, damaged files, attachments and parser limits can hide relevant results.
        </p>
      </div>
      <div class="p-3 bg-bg-secondary rounded-lg border border-border/50">
        <div class="font-medium text-txt text-sm">Project records</div>
        <p class="text-xs text-txt-muted mt-1">
          Search the project database using SQLite FTS (full-text search) for bookmarks, notes, and file metadata.
          Recent searches are saved and can be re-run quickly.
        </p>
      </div>
      <div class="p-3 bg-bg-secondary rounded-lg border border-border/50">
        <div class="font-medium text-txt text-sm">Deduplication</div>
        <p class="text-xs text-txt-muted mt-1">
          Identify duplicate files across evidence containers using hash-based comparison.
          Available via <strong>Tools → Deduplication</strong>.
          Check timestamps and device history when investigating how a file moved.
        </p>
      </div>
    </div>

    <div class="space-y-3">
      <h4 class="font-semibold text-txt text-sm">How to Use Search</h4>
      <div class="text-txt-secondary text-sm space-y-1 ml-1">
        <p><strong>1.</strong> Press <Kbd keys="Cmd+F" muted /> to open the Search panel.</p>
        <p><strong>2.</strong> Type your search query — matching files appear in real time as you type.</p>
        <p><strong>3.</strong> Click any result to navigate to the file in the evidence tree and open it for viewing.</p>
        <p><strong>4.</strong> Choose <strong>Project records</strong> in the scope menu to find bookmarks and notes.</p>
      </div>

      <h4 class="font-semibold text-txt text-sm">How to Use Deduplication</h4>
      <div class="text-txt-secondary text-sm space-y-1 ml-1">
        <p><strong>1.</strong> First compute hashes for all evidence files (see Hash Verification section).</p>
        <p><strong>2.</strong> Open <strong>Tools → Deduplication</strong> from the sidebar (overlapping pages icon).</p>
        <p><strong>3.</strong> Results show groups of identical files across containers — each group shares the same hash.</p>
        <p><strong>4.</strong> Compare the locations and timestamps with other evidence of file transfers.</p>
      </div>
    </div>

    <div class="p-3 bg-info/10 border border-info/20 rounded-lg text-sm">
      <p class="text-info font-medium mb-1">Cross-device file tracking</p>
      <p class="text-txt-secondary text-xs">
        Matching file hashes can help you locate identical content on multiple devices. To determine who copied a file,
        when and in which direction, corroborate the match with other evidence.
      </p>
    </div>
  </div>
);
