import { For, Show } from "solid-js";
import type { Coverage } from "../../api/search";

const labels: Record<string, string> = {
  extracted: "Decoded text",
  directory: "Folders",
  empty: "Zero-byte files",
  metadata_only: "Names and paths only",
  partial: "Partial or truncated",
  unsupported: "Unsupported format",
  encrypted: "Encrypted",
  failed: "Extraction failed",
  unreadable: "Read failed",
  oversized: "Over parser size limit",
  empty_text: "No usable text",
  unknown: "Unknown",
};

function quantity(n: number, unit: string) {
  return `${n.toLocaleString()} ${unit}${n === 1 ? "" : "s"}`;
}

// A names-only pass leaves every nonempty file in "limited". This tells us
// nothing about which files will be readable when extraction is requested.
export function coverageDescription(coverage: Coverage) {
  if (coverage.status === "unavailable") return "Coverage unavailable";
  if (coverage.status === "empty") return "No indexed entries";
  const counts = coverage.counts ?? {};
  const total =
    coverage.total ?? Object.values(counts).reduce((a, b) => a + b, 0);
  const folders = counts.directory ?? 0;
  const files = total - folders;
  const namesOnly = counts.metadata_only ?? 0;
  const parts = [quantity(files, "file"), quantity(folders, "folder")];
  if (namesOnly > 0 && namesOnly === files - (counts.empty ?? 0)) {
    parts.push("Names and paths only");
  } else {
    if (namesOnly) parts.push(`${namesOnly.toLocaleString()} names only`);
    const unreadable = counts.unreadable ?? 0;
    const limited = (coverage.limited ?? 0) - namesOnly - unreadable;
    if (limited > 0)
      parts.push(
        `${limited.toLocaleString()} with limited or unavailable text`,
      );
    if (unreadable) parts.push(quantity(unreadable, "read failure"));
  }
  if (coverage.inventoryRecorded === false) parts.push("Inventory unconfirmed");
  return parts.join(" · ");
}

export function EvidenceCoverage(props: {
  coverage: Coverage;
  onInspect: (key: string) => void;
}) {
  let details!: HTMLDetailsElement;
  const counts = () => props.coverage.counts ?? {};
  const entries = () => Object.entries(counts()).filter(([, n]) => n > 0);
  return (
    <details ref={details} class="px-4 py-2 text-xs border-b border-border">
      <summary
        class="cursor-pointer"
        classList={{ "text-warning": props.coverage.status !== "indexed" }}
      >
        Coverage · entire index · {coverageDescription(props.coverage)}
      </summary>
      <div class="mt-2 max-h-36 overflow-y-auto space-y-1.5">
        <Show when={props.coverage.status === "unavailable"}>
          <p>Rebuild the index to check which files are searchable.</p>
        </Show>
        <Show when={props.coverage.status === "empty"}>
          <p>Check the evidence paths and rescan the evidence folder.</p>
        </Show>
        <Show
          when={
            props.coverage.inventoryRecorded === false &&
            props.coverage.status !== "empty"
          }
        >
          <p class="text-warning">
            No completed image inventory recorded. Check source paths, segments
            and indexing errors before ruling out a match.
          </p>
        </Show>
        <Show when={counts().metadata_only}>
          <p>
            Index file contents to search inside supported files. A names-only
            scan skips text extraction.
          </p>
        </Show>
        <Show when={counts().unreadable}>
          <p class="text-warning">
            For read failures, check that all image segments are available and
            retry indexing.
          </p>
        </Show>
        <Show when={entries().length > 0}>
          <p>
            Choose a group to search all evidence, replacing the current query
            and filters.
          </p>
          <div class="grid grid-cols-2 gap-x-4 gap-y-1">
            <For each={entries()}>
              {([key, count]) => (
                <button
                  type="button"
                  class="flex items-center justify-between gap-2 text-left text-accent hover:underline"
                  title={`Search all evidence for coverage:${key}`}
                  onClick={() => {
                    details.open = false;
                    props.onInspect(key);
                  }}
                >
                  <span>{labels[key] ?? key}</span>
                  <span class="tabular-nums">{count.toLocaleString()}</span>
                  <code class="sr-only">coverage:{key}</code>
                </button>
              )}
            </For>
          </div>
          <p class="text-txt-muted">
            CORE indexes up to{" "}
            {(props.coverage.textLimitBytes ?? 256 * 1024) / 1024} KiB of text
            per file. Structured files over{" "}
            {(props.coverage.sourceLimitBytes ?? 10 * 1024 ** 2) / 1024 ** 2}{" "}
            MiB exceed the parser limit. Review originals for omitted text,
            images and attachments.
          </p>
        </Show>
      </div>
    </details>
  );
}
