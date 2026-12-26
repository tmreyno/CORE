import { createSignal, Show } from "solid-js";
import { open } from "@tauri-apps/plugin-dialog";
import { recheckManifest } from "@/features/acquisition/api/acquisitionManifest";

export function ManifestCheck() {
  const [digest, setDigest] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [result, setResult] = createSignal("");
  const [error, setError] = createSignal("");

  function clearResult() {
    setResult("");
    setError("");
  }

  async function check() {
    clearResult();
    setBusy(true);
    try {
      const path = await open({ multiple: false, filters: [{ name: "CORE manifest", extensions: ["json"] }] });
      if (!path) return;
      const receipt = await recheckManifest(path, digest().trim());
      setResult(`${receipt.path} · ${receipt.segmentCount} segment(s) and any recorded sector log match. Readback passed at acquisition. Manifest SHA-256 ${receipt.sha256}`);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <details class="callout text-xs space-y-2">
      <summary class="cursor-pointer text-sm text-txt">Check acquisition manifest</summary>
      <p>Choose a .core-manifest.json file. Use the open project's record or enter a separately preserved manifest digest. The adjacent checksum alone cannot establish authenticity.</p>
      <label class="block">Manifest SHA-256
        <input class="input w-full font-mono" placeholder="Leave blank to use project history"
          disabled={busy()} value={digest()} onInput={e => { clearResult(); setDigest(e.currentTarget.value); }} />
      </label>
      <button type="button" class="btn btn-secondary" disabled={busy()} onClick={check}>
        {busy() ? "Checking files…" : "Choose manifest and check"}
      </button>
      <Show when={error()}><p role="alert" class="break-all text-error">{error()}</p></Show>
      <Show when={result()}><p role="status" class="break-all">{result()}</p></Show>
    </details>
  );
}
