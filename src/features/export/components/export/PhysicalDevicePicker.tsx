import { createSignal, For, Show } from "solid-js";
import { listPhysicalDisks, type PhysicalDisk } from "@/features/acquisition/api/device";

export function isPhysicalDevice(path: string): boolean {
  return path.startsWith("/dev/") || path.toLowerCase().startsWith("\\\\.\\physicaldrive");
}

/** Whole-device selection must be explicit. Never promote a mounted folder to its parent disk. */
export function PhysicalDevicePicker(props: { onSelect: (device: string) => void }) {
  const [disks, setDisks] = createSignal<PhysicalDisk[]>();
  const [error, setError] = createSignal("");
  const [loading, setLoading] = createSignal(false);
  async function load() {
    setLoading(true);
    setError("");
    try {
      setDisks((await listPhysicalDisks()).filter(d => !d.isBootDisk && d.sizeBytes > 0));
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }
  return (
    <div class="space-y-1 text-xs">
      <button type="button" class="btn-sm" disabled={loading()} onClick={load}>
        {loading() ? "Scanning…" : "List physical disks"}
      </button>
      <Show when={error()}><p class="text-error">{error()}</p></Show>
      <Show when={disks()}>
        <p class="text-txt-muted">Select a whole device for sector imaging. Use a write blocker and a separate destination disk.</p>
        <For each={disks()} fallback={<p>No eligible disks found.</p>}>
          {disk => <button type="button" class="btn-sm block" onClick={() => {
            props.onSelect(disk.devicePath);
            setDisks(undefined);
          }}>{disk.devicePath} · {disk.model} · {disk.sizeBytes.toLocaleString()} bytes {disk.serial}</button>}
        </For>
      </Show>
    </div>
  );
}

export function SectorRecovery(props: { checked: boolean; onChange: (enabled: boolean) => void }) {
  return (
    <div class="space-y-1 text-xs">
      <label class="flex gap-2 items-center">
        <input type="checkbox" checked={props.checked} onChange={e => props.onChange(e.currentTarget.checked)} />
        Zero-fill unreadable sectors after three sector attempts
      </label>
      <p class="text-txt-muted">By default, acquisition stops on an unreadable sector. Any substitution leaves the image unverified. Preserve the .core-sectors.jsonl log with the image.</p>
    </div>
  );
}
