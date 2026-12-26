// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Show, For, Component, Accessor } from "solid-js";
import { HiOutlineDocumentDuplicate } from "@/shared/components/icons";
import type { HashHistoryEntry } from "@/types";
import { validHashInstant } from "@/types/hash";
import { formatHashDate } from "@/utils";

interface HashHistoryProps {
  hashHistory: HashHistoryEntry[];
  reversedHashHistory: Accessor<HashHistoryEntry[]>;
}

export const HashHistory: Component<HashHistoryProps> = (props) => {
  return (
    <Show when={props.hashHistory.length > 0}>
      <div class="info-card">
        <div class="flex items-center justify-between mb-2">
          <span class="info-card-title">🕒 Hash History ({props.hashHistory.length})</span>
        </div>
        <div class="flex flex-col gap-1 max-h-40 overflow-y-auto">
          <For each={props.reversedHashHistory()}>
            {(entry) => {
              const isStored = entry.source === "stored";
              const isVerified = entry.source === "verified" && entry.verified === true;
              const previous = entry.recorded?.verification;
              const source = isStored ? "stored" : isVerified ? "verified" : previous
                ? previous.result === "match" ? "prior match" : "prior mismatch"
                : entry.verified === false ? "mismatch" : entry.comparison_source === "history" ? "repeat"
                : entry.source === "verified" ? "unknown" : entry.source;
              const entryDate = entry.timestamp instanceof Date ? entry.timestamp : new Date(entry.timestamp);
              const raw = entry.recorded?.computed_at;
              const unconfirmed = entry.recorded?.timestamp_recorded === false ||
                (isStored && entry.recorded?.timestamp_recorded == null && entryDate.getTime() === 0);
              const localSource = !unconfirmed && raw && !/(Z|[+-]\d\d:\d\d)$/i.test(raw);
              const hasValidDate = !unconfirmed && !localSource && (!raw || validHashInstant(raw)) && Number.isFinite(entryDate.getTime());
              const isHistoryMatch = entry.comparison_source === "history";
              const shortDateStr = hasValidDate ? formatHashDate(entryDate.toISOString())
                : localSource ? "Source time" : "Unknown";

              const statusLabel =
                entry.verified === true
                  ? "Verified ✓"
                  : entry.verified === false
                    ? "MISMATCH ✗"
                    : isHistoryMatch
                      ? "Repeat match"
                      : undefined;
              
              // Build detailed tooltip
              const tooltipParts = [
                `Algorithm: ${entry.algorithm}`,
                `Hash: ${entry.hash}`,
                `Source: ${isStored ? "Stored reference" : entry.source === "unknown" ? "Unrecorded" : source}`,
              ];
              if (previous) {
                tooltipParts.push(`Recorded comparison: ${previous.result} at ${previous.verified_at}`);
              }
              if (hasValidDate) {
                tooltipParts.push(`Date: ${raw || entryDate.toISOString()}`);
              } else if (localSource) {
                tooltipParts.push(`Source time (zone unrecorded): ${raw}`);
              } else {
                tooltipParts.push(raw ? "Date unconfirmed. The saved value may be a placeholder." : "Date unrecorded.");
              }
              if (statusLabel) {
                tooltipParts.push(`Status: ${statusLabel}`);
              }
              if (entry.verified_against) {
                tooltipParts.push(`Compared against: ${entry.verified_against.substring(0, 16)}...`);
              }
              const tooltipText = tooltipParts.join("\n");
              
              return (
                <div 
                  class={`hash-row ${
                    entry.verified === true 
                      ? 'hash-row-verified' 
                      : entry.verified === false 
                        ? 'hash-row-failed' 
                        : isStored 
                          ? 'hash-row-stored' 
                          : 'hash-row-neutral'
                  }`}
                  title={tooltipText}
                >
                  <span class="text-txt-muted w-24 shrink-0 text-xs cursor-help">
                    {isStored ? '◆ ' : isVerified ? '⟳ ' : ''}{shortDateStr}
                  </span>
                  <span class="text-accent w-12 shrink-0 uppercase">{entry.algorithm}</span>
                  <span class={`min-w-16 shrink-0 text-xs ${
                    isStored 
                      ? 'text-amber-400' 
                      : isVerified 
                        ? 'text-green-400' 
                        : isHistoryMatch
                          ? 'text-accent'
                        : 'text-txt-muted'
                  }`}>
                    {source}
                  </span>
                  <code class="text-txt-secondary font-mono truncate flex-1">{entry.hash}</code>
                  <Show when={entry.verified === true}>
                    <span class="relative inline-flex text-green-400" title="Verified match">
                      <span>✓</span>
                      <span class="absolute left-[3px]">✓</span>
                    </span>
                  </Show>
                  <Show when={entry.verified === false}>
                    <span class="text-red-400 font-bold" title="Hash mismatch!">✗</span>
                  </Show>
                  <Show when={isHistoryMatch}>
                    <span class="text-accent font-semibold" title="Matches previous computation">↺</span>
                  </Show>
                  <button 
                    class="text-txt-muted hover:text-txt-tertiary p-0.5 flex items-center" 
                    onClick={() => navigator.clipboard.writeText(entry.hash)} 
                    title="Copy hash"
                  >
                    <HiOutlineDocumentDuplicate class="w-3 h-3" />
                  </button>
                </div>
              );
            }}
          </For>
        </div>
      </div>
    </Show>
  );
};
