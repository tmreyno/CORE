import { createMemo, createSignal, For, Show } from "solid-js";
import { collectStoredHashes } from "@/features/hashing/hooks/hashUtils";
import type { ContainerInfo, DiscoveredFile } from "@/types";
import {
  HASH_ALGORITHMS,
  algorithmsMatch,
  projectDigestAlgorithm,
  type FileHashInfo,
  type HashAlgorithmName,
} from "@/types/hash";
import { ad1AcquisitionWarnings } from "@/utils/ad1References";

export interface AcquisitionCheckProps {
  file: DiscoveredFile;
  hash?: FileHashInfo;
  error?: string;
  info?: ContainerInfo;
  busy: boolean;
  algorithm: HashAlgorithmName;
  onVerify: (algorithm: HashAlgorithmName) => void;
  stale: boolean;
}

const isAd1 = (file: DiscoveredFile) => /\.ad1$/i.test(file.filename);
const isEwf = (file: DiscoveredFile) => /\.[el]x?01$/i.test(file.filename);
const logical = (algorithm: string) =>
  algorithmsMatch(algorithm, "SHA-1") || algorithmsMatch(algorithm, "MD5");

/** A previous computation and a physical AD1 checksum have different scopes from a stored acquisition hash. */
export function acquisitionLabel(
  file: DiscoveredFile,
  hash: FileHashInfo | undefined,
  error: string | undefined,
  stale: boolean,
): string {
  if (error)
    return /^(?:Embedded (?:SHA-?1|MD5)|Hash) mismatch$/i.test(error) ? "Hash mismatch" : "Check incomplete";
  if (stale) return "Recheck required";
  if (!hash) return "Unchecked";
  if (hash.fromProjectCache) return "Saved hash · recheck";
  if (hash.verified === false) return "Hash mismatch";
  if (!projectDigestAlgorithm(hash.algorithm, hash.hash)) return "Invalid digest";
  const same = hash.verifiedAgainst?.toLowerCase() === hash.hash.toLowerCase();
  if (hash.comparisonSource === "history" && same) return "Prior calculation matches";
  if (hash.verified && hash.comparisonSource === "stored" && same) {
    return isAd1(file) && !logical(hash.algorithm) ? "Physical checksum matches" : "Stored hash matches";
  }
  return "No stored comparison";
}

export function AcquisitionCheck(props: AcquisitionCheckProps) {
  const references = createMemo(() => collectStoredHashes(props.file.path, props.info));
  const valid = createMemo(() =>
    references()
      .map((r) => projectDigestAlgorithm(r.algorithm, r.hash))
      .filter((a) => a !== undefined),
  );
  const [choice, choose] = createSignal<{ path: string; algorithm: HashAlgorithmName }>();
  const selected = createMemo(() => {
    const local = choice();
    if (local?.path === props.file.path) return local.algorithm;
    const matching = valid();
    // Prefer an actual FTK acquisition comparison over a checksum of the parts.
    if (isAd1(props.file)) {
      if (matching.includes("SHA-1")) return "SHA-1";
      if (matching.includes("MD5")) return "MD5";
    }
    const preferred: HashAlgorithmName[] = [props.algorithm, "SHA-256", "SHA-1", "MD5"];
    return (
      preferred.find((a) => matching.includes(a)) ??
      matching[0] ??
      (isAd1(props.file) ? "SHA-1" : props.algorithm)
    );
  });
  const hasReference = () => valid().includes(selected());
  const conflict = createMemo(
    () =>
      new Set(
        references()
          .filter((r) => algorithmsMatch(r.algorithm, selected()))
          .map((r) => r.hash.toLowerCase()),
      ).size > 1,
  );
  // A companion log can change independently of the segment inventory.
  const referenceWarning = createMemo(() => {
    const hash = props.hash;
    if (hash?.comparisonSource !== "stored" || !hash.verified || hash.fromProjectCache || props.stale) return;
    const current = references().filter((r) => algorithmsMatch(r.algorithm, hash.algorithm));
    if (!current.length) return "The previous " + hash.algorithm + " reference is unavailable.";
    if (current.some((r) => r.hash.toLowerCase() !== hash.verifiedAgainst?.toLowerCase()))
      return "The displayed reference differs from the last comparison.";
  });
  const label = () =>
    acquisitionLabel(props.file, props.hash, props.error, props.stale || !!referenceWarning());
  const match = () => label() === "Stored hash matches" || label() === "Physical checksum matches";
  const scope = (algorithm: string) =>
    isAd1(props.file)
      ? logical(algorithm)
        ? "FTK logical acquisition"
        : "Physical segments in order"
      : isEwf(props.file)
        ? "Decoded image data"
        : "File data";

  return (
    <section class="min-w-0 space-y-2 text-xs" aria-label="Acquisition check">
      <div class="flex flex-wrap items-baseline justify-between gap-1">
        <h4 class="text-sm font-semibold text-txt">
          {isAd1(props.file) || isEwf(props.file) ? "Acquisition hash" : "Evidence hash"}
        </h4>
        <span
          role="status"
          class={match() ? "text-success" : label() === "Unchecked" ? "text-txt-muted" : "text-warning"}
        >
          {label()}
        </span>
      </div>
      <Show when={props.error && props.error !== "Hash mismatch"}>
        <p class="select-text break-words text-warning">{props.error}</p>
      </Show>
      <Show when={props.hash}>
        {(hash) => (
          <div class="rounded bg-bg-secondary p-2">
            <span class="text-txt-secondary">
              {hash().fromProjectCache || props.stale ? "Saved" : "Calculated"} · {hash().algorithm}
              <Show when={!hash().fromProjectCache}> · {scope(hash().algorithm)}</Show>
            </span>
            <code class="block select-text break-all">{hash().hash}</code>
            <Show when={hash().computedAt}>
              <span class="text-txt-muted">{hash().computedAt}</span>
            </Show>
          </div>
        )}
      </Show>
      <For
        each={references()}
        fallback={
          <p class="text-txt-muted">
            {props.info ? "No stored reference found." : "Reference metadata unavailable."}
          </p>
        }
      >
        {(ref) => (
          <div>
            <span class="text-txt-secondary">
              {ref.source === "companion" ? "Companion log" : "Container"} · {ref.algorithm}
            </span>
            <code class="block select-text break-all">{ref.hash}</code>
          </div>
        )}
      </For>
      <Show when={referenceWarning()}>
        {(message) => <p class="text-warning">{message()} Check the source again.</p>}
      </Show>
      <Show when={conflict()}>
        <p class="text-warning">The stored {selected()} references disagree. Check their sources.</p>
      </Show>
      <For each={ad1AcquisitionWarnings(props.info?.ad1)}>
        {(warning) => <p class="break-words text-warning">{warning}</p>}
      </For>
      <div class="flex flex-wrap items-center gap-2">
        <select
          aria-label="Hash algorithm for this image"
          class="rounded border border-border bg-bg-secondary px-2 py-1 text-txt"
          disabled={props.busy}
          value={selected()}
          onChange={(e) =>
            choose({ path: props.file.path, algorithm: e.currentTarget.value as HashAlgorithmName })
          }
        >
          <For each={Object.values(HASH_ALGORITHMS)}>{(a) => <option value={a}>{a}</option>}</For>
        </select>
        <button
          type="button"
          class="btn btn-sm btn-secondary"
          disabled={props.busy}
          onClick={() => props.onVerify(selected())}
        >
          {hasReference() ? "Verify" : "Calculate"} {selected()}
        </button>
      </div>
      <p class="text-txt-secondary">
        {scope(selected())}
        <Show when={!hasReference()}> · No stored {selected()} reference available</Show>
      </p>
    </section>
  );
}
