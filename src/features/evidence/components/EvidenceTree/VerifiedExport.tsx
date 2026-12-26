import { createSignal, For, onMount, Show } from "solid-js";
import { Channel } from "@tauri-apps/api/core";
import * as native from "@/features/evidence/api/native";
import { open } from "@tauri-apps/plugin-dialog";
import type { VfsEntry } from "@/types/vfs";

type Source = { containerPath: string; entry: VfsEntry };
type Status = {
  directory: string;
  entries: number;
  streams: number;
  bytes: number;
  manifestSha256: string | null;
};
type Phase =
  | "ready"
  | "running"
  | "cancelling"
  | "cancelled"
  | "failed"
  | "verified"
  | "incomplete"
  | "complete"
  | "unknown";
const pendingKey = "core.pendingNtfsExport";
const [selection, select] = createSignal<Source>();
const [phase, change] = createSignal<Phase>("ready");
const [status, update] = createSignal<Status>();
const [message, notify] = createSignal("");
let modal: HTMLDialogElement | undefined;
const busy = () => phase() === "running" || phase() === "cancelling";
const labels: Record<Phase, string> = {
  ready: "Verified export",
  running: "Exporting and verifying",
  cancelling: "Cancelling export",
  cancelled: "Export cancelled",
  failed: "Export failed",
  verified: "Export verified",
  incomplete: "Incomplete export detected",
  complete: "Previous export completed",
  unknown: "Previous export status unknown",
};

export function requestVerifiedExport(containerPath: string, entry: VfsEntry) {
  if (!modal || modal.open || busy()) return;
  select({ containerPath, entry });
  update(undefined);
  change("ready");
  notify("");
  modal.showModal();
}

export function VerifiedExportDialog() {
  const [destination, setDestination] = createSignal("");
  const [stream, setStream] = createSignal("all");
  let operationId = "";
  const remember = (directory?: string) => {
    try {
      if (directory) localStorage.setItem(pendingKey, directory);
      else localStorage.removeItem(pendingKey);
    } catch {
      notify("Restart detection is unavailable in this window.");
    }
  };
  onMount(async () => {
    let directory: string | null;
    try {
      directory = localStorage.getItem(pendingKey);
    } catch {
      return;
    }
    if (!directory || !modal) return;
    const result = await native.vfsExportStatus({ directory }).catch(() => "unknown");
    if (modal.open || busy()) return;
    select(undefined);
    change(result === "incomplete" || result === "complete" ? result : "unknown");
    notify(directory);
    modal.showModal();
  });
  async function start() {
    const source = selection();
    if (!source || !destination() || phase() !== "ready") return;
    operationId = crypto.randomUUID();
    const id = operationId;
    const progress = new Channel<Status>();
    let tracked = false;
    progress.onmessage = (value) => {
      if (operationId !== id || !busy()) return;
      update(value);
      if (!tracked) {
        remember(value.directory);
        tracked = true;
      }
    };
    change("running");
    notify("");
    try {
      const result = await native.vfsExportVerified<Status>({
        containerPath: source.containerPath,
        root: source.entry.path,
        destination: destination(),
        stream: stream() === "all" ? null : stream().slice(1),
        operationId,
        progress,
      });
      if (!/^[a-f0-9]{64}$/.test(result.manifestSha256 ?? ""))
        throw new Error("Missing manifest digest");
      update(result);
      change("verified");
      remember();
    } catch (error) {
      const reason = String(error);
      change(reason === "Export cancelled" ? "cancelled" : "failed");
      notify(reason);
      if (tracked) {
        const remaining = await native.vfsExportStatus({
          directory: status()?.directory,
        }).catch(() => "unknown");
        if (operationId === id && remaining === "unknown" && reason === "Export cancelled") remember();
      }
    }
  }
  async function cancel() {
    if (phase() !== "running") return;
    change("cancelling");
    try {
      const accepted = await native.cancelExport({ operationId });
      if (!accepted && phase() === "cancelling") change("running");
    } catch (error) {
      if (phase() === "cancelling") {
        change("running");
        notify(String(error));
      }
    }
  }
  return (
    <dialog
      ref={modal}
      aria-labelledby="verified-export-title"
      data-export-phase={phase()}
      class="m-auto w-[32rem] max-w-[92vw] rounded-lg border border-border bg-bg-panel text-txt shadow-xl backdrop:bg-black/50 p-5"
      onCancel={(e) => {
        if (busy()) e.preventDefault();
      }}
      onClose={() => {
        setStream("all");
        setDestination("");
        if (!selection()) remember();
      }}
    >
      <h2 id="verified-export-title" class="font-semibold text-base" aria-live="polite">
        {labels[phase()]}
      </h2>
      <div class="space-y-3 my-4 text-sm">
        <Show when={selection()}>
          {(s) => (
            <>
              <div class="break-all font-mono text-xs">{s().entry.path}</div>
              <Show when={phase() === "ready"}>
                <Show when={!s().entry.isDir && s().entry.ntfs?.streams.some((x) => x.name)}>
                  <label class="block">
                    Data streams
                    <select
                      class="input w-full"
                      value={stream()}
                      onChange={(e) => setStream(e.currentTarget.value)}
                    >
                      <option value="all">All streams</option>
                      <For each={s().entry.ntfs?.streams}>
                        {(item) => (
                          <option value={"s" + item.name}>
                            {item.name ? ":" + item.name : "Default stream"} ·{" "}
                            {item.size.toLocaleString()} bytes
                          </option>
                        )}
                      </For>
                    </select>
                  </label>
                </Show>
                <p>
                  CORE creates a private folder, checks each saved stream against its source using
                  SHA-256 and writes a report and manifest.
                </p>
                <label class="block" for="verified-destination">
                  Destination folder
                </label>
                <div class="flex gap-2">
                  <input
                    id="verified-destination"
                    class="input flex-1 min-w-0"
                    value={destination()}
                    placeholder="Choose an existing folder"
                    onInput={(e) => setDestination(e.currentTarget.value)}
                  />
                  <button
                    class="btn btn-secondary"
                    onClick={async () => {
                      try {
                        const dir = await open({
                          directory: true,
                          multiple: false,
                          title: "Choose export destination",
                        });
                        if (dir) setDestination(dir);
                      } catch (e) {
                        notify(String(e));
                      }
                    }}
                  >
                    Browse…
                  </button>
                </div>
              </Show>
            </>
          )}
        </Show>
        <Show when={busy()}>
          <progress class="w-full accent-accent" aria-label="Verifying output" />
        </Show>
        <Show when={status()}>
          {(s) => (
            <>
              <p class="tabular-nums">
                {s().entries.toLocaleString()} entries · {s().streams.toLocaleString()} streams ·{" "}
                {s().bytes.toLocaleString()} bytes
              </p>
              <p class="break-all font-mono text-xs">{s().directory}</p>
              <Show when={phase() === "verified"}>
                <p>Manifest SHA-256</p>
                <code class="block break-all text-xs">{s().manifestSha256}</code>
                <p>See Export report.txt and manifest.jsonl in the export folder.</p>
              </Show>
            </>
          )}
        </Show>
        <Show when={!selection()}>
          <p>
            Inspect the destination before using these files. Restart detection checks the manifest
            marker only. It does not revalidate the files.
          </p>
        </Show>
        <Show when={message()}>
          <p role="status" class="break-all">
            {message()}
          </p>
        </Show>
      </div>
      <div class="flex justify-end gap-2">
        <Show
          when={busy()}
          fallback={
            <button class="btn btn-secondary" onClick={() => modal?.close()}>
              Close
            </button>
          }
        >
          <button class="btn btn-secondary" disabled={phase() === "cancelling"} onClick={cancel}>
            Cancel export
          </button>
        </Show>
        <Show when={phase() === "ready"}>
          <button class="btn btn-primary" disabled={!destination().trim()} onClick={start}>
            Export and verify
          </button>
        </Show>
      </div>
    </dialog>
  );
}
