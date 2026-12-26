import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { expect, it } from "vitest";
import { HashBadge } from "@/features/hashing/components/hash-badge/HashBadgeComponent";
import { HashDisplay } from "./HashDisplay";
import { HashHistory } from "./HashHistory";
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

it("shows unknown references and prior comparisons separately from current verification", () => {
  const host = document.createElement("div");
  const base = { algorithm: "SHA-256", hash: "a".repeat(64), timestamp: new Date(0) };
  const entries = [
    { ...base, source: "unknown" as const },
    { ...base, source: "stored" as const },
    { ...base, source: "verified" as const, verified: false },
    { ...base, source: "verified" as const, recorded: {
      computed_at: "2026-01-01T00:00:00Z",
      verification: { result: "match" as const, verified_against: base.hash, verified_at: "2026-01-01T00:01:00Z" },
    } },
  ];
  const dispose = render(() => <HashHistory hashHistory={entries} reversedHashHistory={() => entries} />, host);
  try {
    expect(host.textContent).toContain("unknown");
    expect(host.textContent).toContain("stored");
    expect(host.textContent).toContain("prior match");
    expect(host.textContent).toContain("mismatch");
    expect(host.textContent).not.toContain("verified");
    expect(host.querySelectorAll(".hash-row-verified")).toHaveLength(0);
  } finally { dispose(); }
});

it("shows ambiguous and real epoch source dates separately without changing a local wall time", () => {
  const host = document.createElement("div");
  const base = { source: "stored" as const, algorithm: "MD5", hash: "f".repeat(32), timestamp: new Date(0) };
  const epoch = "1970-01-01T00:00:00.000Z";
  const entries = [
    { ...base, recorded: { computed_at: epoch, timestamp_recorded: false } },
    { ...base, recorded: { computed_at: epoch, timestamp_recorded: true } },
    { ...base, recorded: { computed_at: "2026-12-25 6:8:3", timestamp_recorded: true } },
    { ...base, recorded: { computed_at: "", timestamp_recorded: false } },
  ];
  const dispose = render(() => <HashHistory hashHistory={entries} reversedHashHistory={() => entries} />, host);
  try {
    const rows = [...host.querySelectorAll(".hash-row")];
    expect(rows[0].textContent).toContain("Unknown");
    expect(rows[0].getAttribute("title")).toContain("Date unconfirmed");
    expect(rows[1].getAttribute("title")).toContain(epoch);
    expect(rows[2].getAttribute("title")).toContain("Source time (zone unrecorded): 2026-12-25 6:8:3");
    expect(rows[3].getAttribute("title")).toContain("Date unrecorded");
  } finally { dispose(); }
});
