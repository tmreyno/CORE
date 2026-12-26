import { createSignal, Show } from "solid-js";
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
        Compare each file with its stored MD5 and SHA-1 values. The acquisition log covers a separate check.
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
                <p class="text-xs text-warning">{check().readErrors.join(" · ")}</p>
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
