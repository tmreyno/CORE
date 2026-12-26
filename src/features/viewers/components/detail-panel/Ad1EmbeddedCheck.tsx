import { createSignal, For, Show } from "solid-js";
import * as native from "@/features/viewers/api/native";

interface EmbeddedCheck {
  matched: number;
  mismatched: number;
  noDigest: number;
  unreadable: number;
  readErrors: string[];
  md5Checked: number;
  sha1Checked: number;
  examples: string[];
}

/** Mount inside the keyed evidence selection so results stay with their source. */
export function Ad1EmbeddedCheck(props: { path: string; busy: boolean }) {
  const [checking, setChecking] = createSignal(false);
  const [result, setResult] = createSignal<EmbeddedCheck>();
  const [error, setError] = createSignal("");

  async function verify() {
    if (checking() || props.busy) return;
    setResult(undefined);
    setError("");
    setChecking(true);
    try {
      setResult(await native.ad1VerifyEmbedded<EmbeddedCheck>({ path: props.path }));
    } catch (reason) {
      setError(String(reason).replace(/^Incomplete \((.*)\)$/i, "$1"));
    } finally {
      setChecking(false);
    }
  }

  return (
    <section class="space-y-2 rounded-lg border border-border p-3 text-sm">
      <button type="button" class="btn-sm" disabled={checking() || props.busy} onClick={verify}>
        {checking() ? "Checking embedded files…" : result() ? "Recheck embedded files" : "Verify embedded files"}
      </button>
      <p class="text-xs text-txt-secondary">
        Check whole files with stored MD5 or SHA-1 values, including blocks
        skipped during indexing. Acquisition verification is separate.
      </p>
      <div role="status" class="break-words">
        <Show when={error()}>
          <p class="text-warning">Verification incomplete. {error()}</p>
        </Show>
        <Show when={result()}>
          {(check) => (
            <>
              <Show when={check().unreadable}>
                <p class="text-warning">Verification incomplete. Unreadable files — {check().unreadable}</p>
                <details class="mt-1 text-xs" open={check().unreadable <= 5}>
                  <summary class="cursor-pointer text-accent">
                    Read errors · {check().readErrors.length} of {check().unreadable} files
                  </summary>
                  <ul class="mt-1 max-h-44 overflow-y-auto space-y-1 select-text">
                    <For each={check().readErrors}>{reason =>
                      <li class="border-t border-border py-1 break-all">{reason}</li>
                    }</For>
                  </ul>
                </details>
              </Show>
              <p classList={{ "text-warning": !!check().unreadable || !!check().mismatched || !!check().noDigest || !check().matched }}>
                {check().matched} matched · {check().mismatched} mismatched · {check().noDigest} without a stored digest
              </p>
              <p class="text-xs text-txt-secondary">
                Compared {check().md5Checked} MD5 and {check().sha1Checked} SHA-1 values.
              </p>
              <Show when={check().examples.length}>
                <p class="text-warning">Mismatched files include {check().examples.join(", ")}</p>
              </Show>
            </>
          )}
        </Show>
      </div>
    </section>
  );
}
