import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { expect, it } from "vitest";
import { HashBadge } from "@/features/hashing/components/hash-badge/HashBadgeComponent";
import { HashDisplay } from "./HashDisplay";
import type { FileHashInfo } from "@/types/hash";

it("labels a saved hash, retains the matching FTK reference and shows a fresh result on recheck", () => {
  const host = document.createElement("div");
  const hash = "7".repeat(40);
  const [current, setCurrent] = createSignal<FileHashInfo>({
    algorithm: "SHA-1", hash, verified: null, fromProjectCache: true,
  });
  const dispose = render(() => <>
    <HashBadge fileHash={current()} />
    <HashDisplay isAd1 fileHash={current()} isHashing={() => false} currentProgress={() => 0}
      selectedHashAlgorithm="SHA-1" storedHashes={[{ algorithm: "SHA1", hash, source: "companion" }]} />
  </>, host);
  try {
    expect(host.textContent).toContain("Saved hash");
    expect(host.textContent).toContain("Stored Reference");
    expect(host.textContent).toContain("Recompute this hash");
    expect(host.querySelector('[title^="Saved SHA-1"]')).not.toBeNull();
    setCurrent({ algorithm: "SHA-1", hash, verified: true, comparisonSource: "stored" });
    expect(host.textContent).not.toContain("Recompute this hash");
    expect(host.textContent).toContain("Hash matches stored value");
    expect(host.querySelector('[title^="VERIFIED"]')).not.toBeNull();
  } finally {
    dispose();
  }
});
