import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { expect, it } from "vitest";
import { HashBadge } from "../HashBadgeComponent";
import type { HashBadgeProps } from "../types";

it("removes the displayed verification on retry even when a prior digest matches", () => {
  const element = document.createElement("div");
  const [current, setCurrent] = createSignal<HashBadgeProps["fileHash"]>({
    hash: "a".repeat(32), algorithm: "MD5", verified: true,
  });
  const dispose = render(() => (
    <HashBadge fileHash={current()} hashHistory={[
      { algorithm: "MD5", hash: "a".repeat(32), timestamp: new Date(), source: "verified", verified: true },
    ]} />
  ), element);
  try {
    expect(element.querySelector('[title^="VERIFIED"]')).not.toBeNull();
    setCurrent(null);
    expect(element.querySelector('[title^="VERIFIED"]')).toBeNull();
    setCurrent({ hash: "b".repeat(32), algorithm: "MD5", verified: false });
    expect(element.querySelector('[title*="MISMATCH"]')).not.toBeNull();
  } finally {
    dispose();
  }
});
