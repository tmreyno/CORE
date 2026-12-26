// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Show, For, Component, Accessor, createMemo } from "solid-js";
import { HiOutlineLockClosed, HiOutlineDocumentDuplicate, HiOutlineCheck, HiOutlineExclamationTriangle } from "@/shared/components/icons";
import { CoreProgressBar } from "@core-suite/icons";
import { algorithmsMatch, type FileHashInfo } from "@/types/hash";
import type { StoredHash, HashAlgorithm } from "@/types";
import { formatHashDate } from "@/utils";

interface HashDisplayProps {
  isAd1?: boolean;
  fileHash: FileHashInfo | undefined;
  isHashing: Accessor<boolean>;
  currentProgress: Accessor<number>;
  selectedHashAlgorithm: HashAlgorithm;
  storedHashes: StoredHash[];
}

export const HashDisplay: Component<HashDisplayProps> = (props) => {
  const matchingStoredHashes = createMemo(() => {
    const algorithm = props.fileHash?.algorithm?.toLowerCase();
    if (!algorithm) return [];
    return props.storedHashes.filter((stored) => algorithmsMatch(stored.algorithm, algorithm));
  });

  const computedAt = createMemo(() => {
    const timestamp = props.fileHash?.computedAt;
    return timestamp ? formatHashDate(timestamp) : "";
  });

  return (
    <>
      <Show when={props.isAd1}>
        <p class="text-xs text-txt-muted">
          Use MD5 or SHA-1 to check the FTK acquisition log. Other algorithms hash the physical segments in order.
          Recompute older results made with segment hashing before drawing conclusions.
        </p>
      </Show>
      {/* Hash progress */}
      <Show when={props.isHashing()}>
        <div class="progress-card">
          <div class="progress-header">
            <span class="progress-title">
              <HiOutlineLockClosed class="w-4 h-4" /> Hashing with {props.selectedHashAlgorithm.toUpperCase()}...
            </span>
            <span class="progress-value">{props.currentProgress().toFixed(1)}%</span>
          </div>
          <CoreProgressBar progress={props.currentProgress()} height={8} />
        </div>
      </Show>
      
      {/* Computed hash card */}
      <Show when={props.fileHash && !props.isHashing()}>
        <div class={`rounded-lg border p-3 ${
          props.fileHash!.verified === true 
            ? 'bg-green-900/20 border-green-500/50' 
            : props.fileHash!.verified === false 
              ? 'bg-red-900/20 border-red-500/50' 
              : 'bg-bg-panel/50 border-border/50'
        }`}>
          <div class="flex items-center gap-2 mb-2">
            <span class="text-sm text-accent font-medium">
              <HiOutlineLockClosed class="w-4 h-4 inline" /> {props.fileHash!.algorithm}
            </span>
            
            <Show when={props.fileHash!.verified === true}>
              <span class="inline-flex items-center gap-1 text-xs text-green-400 font-semibold">
                <span class="relative inline-flex">
                  <span>✓</span>
                  <span class="absolute left-[3px]">✓</span>
                </span>
                <span class="ml-1">VERIFIED</span>
              </span>
            </Show>
            
            <Show when={props.fileHash!.verified === false}>
              <span class="text-xs text-red-400 font-semibold flex items-center gap-1">
                <span class="font-bold">✗</span>
                MISMATCH
              </span>
            </Show>
            
            <Show when={props.fileHash!.verified === null}>
              <span class="text-xs text-txt-secondary flex items-center gap-1">
                {props.fileHash!.fromProjectCache ? "Saved hash" : "Computed"}
              </span>
            </Show>
            
            <button 
              class="ml-auto text-sm hover:bg-bg-hover p-1 rounded flex items-center" 
              onClick={() => navigator.clipboard.writeText(props.fileHash!.hash)} 
              title="Copy hash"
            >
              <HiOutlineDocumentDuplicate class="w-4 h-4" />
            </button>
          </div>
          
          <code class="block text-xs font-mono text-txt-tertiary break-all bg-bg/50 p-2 rounded">
            {props.fileHash!.hash}
          </code>
          
          <Show when={props.fileHash!.verified === true}>
            <div class="mt-2 text-xs text-green-400 flex items-center gap-1">
              <span class="relative inline-flex">
                <span>✓</span>
                <span class="absolute left-[3px]">✓</span>
              </span>
              <span class="ml-1">Hash matches stored value from container/companion</span>
            </div>
          </Show>
          
          <Show when={props.fileHash!.comparisonSource === "history"}>
            <div class="mt-2 text-xs text-accent flex items-center gap-1">
              <HiOutlineCheck class="w-3 h-3" />
              <span class="ml-1">Hash matches a previous computation in local history</span>
            </div>
          </Show>
          
          <Show when={props.fileHash!.verified === false}>
            <div class="mt-2 text-xs text-red-400 flex items-center gap-1">
              <HiOutlineExclamationTriangle class="w-3 h-3" />
              {props.isAd1
                ? "The AD1 hash differs from the reference. Check the companion log and verify embedded files separately."
                : "Computed hash does not match the stored hash."}
            </div>
          </Show>

          <Show when={computedAt()}>
            <div class="mt-2 text-xs text-txt-muted">Computed: {computedAt()}</div>
          </Show>

          <Show when={matchingStoredHashes().length > 0}>
            <div class="mt-3 border-t border-border/50 pt-2">
              <div class="mb-1 text-2xs uppercase tracking-wider text-txt-muted">Stored Reference</div>
              <div class="flex flex-col gap-1">
                <For each={matchingStoredHashes()}>
                  {(stored) => (
                    <div class="text-xs">
                      <div class="font-mono text-txt-secondary break-all">{stored.hash}</div>
                      <div class="text-txt-muted">
                        {(stored.source || "container").toUpperCase()}
                        <Show when={stored.timestamp}>
                          <span> • {formatHashDate(stored.timestamp!)}</span>
                        </Show>
                      </div>
                    </div>
                  )}
                </For>
              </div>
            </div>
          </Show>
          
          <Show when={props.fileHash!.fromProjectCache}>
            <div class="mt-2 text-xs text-warning">Recompute this hash to check the current segments and include the result in a report.</div>
          </Show>
          <Show when={!props.fileHash!.fromProjectCache && props.fileHash!.verified === null && !props.fileHash!.comparisonSource && props.storedHashes.length === 0}>
            <div class="mt-2 text-xs text-txt-muted">No stored reference available for comparison.</div>
          </Show>
        </div>
      </Show>
    </>
  );
};
