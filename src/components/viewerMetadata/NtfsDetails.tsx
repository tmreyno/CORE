import { For, Show } from "solid-js";
import type { NtfsMetadata, NtfsTimes } from "../../types/vfs";
import { MetadataRow } from "./shared";

/** Split at whole seconds before converting to Number so sub-millisecond ticks survive. */
export function formatFiletime(raw: string): string {
  if (!/^\d{1,20}$/.test(raw)) return "Invalid FILETIME";
  const ticks = BigInt(raw);
  if (ticks === 0n) return "Unset";
  if (ticks > 0x7fffffffffffffffn) return "Invalid FILETIME";
  const date = new Date(Number(ticks / 10000000n - 11644473600n) * 1000);
  const fraction = (ticks % 10000000n).toString().padStart(7, "0");
  return date.toISOString().replace("T", " ").replace(".000Z", "." + fraction + " UTC");
}

function Timestamps(props: { label: string; value: NtfsTimes | null }) {
  return (
    <div class="space-y-1">
      <div class="text-2xs font-mono text-txt-muted">{props.label}</div>
      <Show when={props.value} fallback={<span class="text-xs text-txt-muted">Unavailable</span>}>
        {times => <For each={["created", "modified", "changed", "accessed"] as const}>
          {key => <MetadataRow mono label={key === "changed" ? "MFT change" : key[0].toUpperCase() + key.slice(1)}
            value={formatFiletime(times()[key])} />}
        </For>}
      </Show>
    </div>
  );
}

export function NtfsDetails(props: { value: NtfsMetadata }) {
  return (
    <section class="pt-2 border-t border-border/50 space-y-2">
      <div class="text-2xs uppercase tracking-wider font-medium text-txt-muted">NTFS</div>
      <div>
        <MetadataRow label="MFT record" value={String(props.value.record)} mono />
        <MetadataRow label="Sequence" value={String(props.value.sequence)} />
        <MetadataRow label="References" value={String(props.value.referenceCount)} />
        <Show when={props.value.namespace !== null}>
          <MetadataRow label="Namespace" value={["POSIX", "Win32", "DOS", "Win32 and DOS"][props.value.namespace!] ?? "Unknown"} />
        </Show>
        <Show when={props.value.reparsePoint}><span class="badge badge-info">Reparse point</span></Show>
      </div>
      <Timestamps label="$STANDARD_INFORMATION" value={props.value.standardInformation} />
      <Timestamps label="$FILE_NAME" value={props.value.fileName} />
      <For each={props.value.streams}>{stream =>
        <div class="space-y-1">
          <div class="text-xs font-mono break-all">{stream.name ? ":" + stream.name + ":$DATA" : "::$DATA"}</div>
          <MetadataRow label="Storage" value={stream.resident ? "Resident" : "Nonresident"} />
          <MetadataRow label="Logical" value={stream.size.toLocaleString() + " bytes"} />
          <MetadataRow label="Allocated" value={stream.resident ? "Inside MFT record" :
            stream.allocatedBytes === null ? "Unavailable" : stream.allocatedBytes.toLocaleString() + " bytes"} />
        </div>
      }</For>
    </section>
  );
}
