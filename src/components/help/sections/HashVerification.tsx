// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { Component } from "solid-js";

export const HashVerificationContent: Component = () => (
  <div class="space-y-4">
    <p class="text-txt-secondary leading-relaxed">
      Open <strong>Project → Evidence integrity</strong> and select an image. Choose a hash algorithm with a trusted acquisition reference. A saved result describes an earlier check.
    </p>

    <div class="space-y-3">
      <h4 class="font-semibold text-txt text-sm">Hashing Workflows</h4>
      
      <div class="space-y-2">
        <div class="p-3 bg-bg-secondary rounded-lg border border-border/50">
          <div class="font-medium text-txt text-sm">Hash Active File</div>
          <p class="text-xs text-txt-muted mt-1">
            Select an evidence file in the left panel, then use <strong>Tools → Hash Active File</strong> or the toolbar hash button.
            Results appear in the right panel.
          </p>
        </div>
        <div class="p-3 bg-bg-secondary rounded-lg border border-border/50">
          <div class="font-medium text-txt text-sm">Hash Selected Files</div>
          <p class="text-xs text-txt-muted mt-1">
            Multi-select evidence files using checkboxes, then use <strong>Tools → Hash Selected Files</strong>.
            A batch queue processes files with progress tracking.
          </p>
        </div>
        <div class="p-3 bg-bg-secondary rounded-lg border border-border/50">
          <div class="font-medium text-txt text-sm">Verify all evidence</div>
          <p class="text-xs text-txt-muted mt-1">
            Use <strong>Tools → Verify all evidence</strong> to compute hashes for every discovered evidence file.
            Results are saved to the project database.
          </p>
        </div>
        <div class="p-3 bg-bg-secondary rounded-lg border border-border/50">
          <div class="font-medium text-txt text-sm">E01/L01 Verification</div>
          <p class="text-xs text-txt-muted mt-1">
            EWF containers (E01, L01) include embedded hash values from acquisition. Right-click any E01/L01 → <strong>Verify Container</strong> 
            to re-compute the hash over the entire image data and compare against the stored value.
            A match confirms the file has not been altered since acquisition.
          </p>
        </div>
      </div>

      <h4 class="font-semibold text-txt text-sm">Review an image</h4>
      <ol class="list-decimal pl-5 text-txt-secondary text-sm space-y-2">
        <li>Use <strong>Refresh segments</strong> to check E01 and AD1 part names, sizes and headers. Restore missing parts from a trusted source before verifying.</li>
        <li>Record the evidence role. A reconstruction has its own results. Keep the original and any working copies separate.</li>
        <li>Compare the calculated acquisition digest with the stored value. For AD1, MD5 and SHA-1 check the logical acquisition against the FTK reference. Other AD1 algorithms read physical parts in order.</li>
        <li>On AD1, select <strong>Verify embedded files</strong> to check whole files with stored digests. Expand read errors to find the first failed block per file and bookmark an issue. A block can span multiple parts.</li>
        <li>Use <strong>Inspect index failures</strong> to see paths that failed during text extraction. The index can skip damaged content outside the ranges it reads.</li>
      </ol>
      <div class="p-3 bg-info/10 border border-info/20 rounded-lg text-sm">
        <p class="text-info font-medium mb-1">Stored hashes</p>
        <p class="text-txt-secondary text-xs">
          A stored digest is a reference. Verification reads the evidence and compares the result with that reference.
          A match with a previous local calculation has a different meaning. Missing data can prevent a comparison altogether.
        </p>
      </div>
    </div>
  </div>
);
