import { it, expect, vi } from "vitest";
import { render } from "solid-js/web";
import { createSignal } from "solid-js";
import { ReviewDecision, type Verdict } from "./Workspace";

it("commits one decision per change and allows returning to pending", () => {
  const root = document.body.appendChild(document.createElement("div"));
  const [verdict, setVerdict] = createSignal<Verdict>("Pending");
  const change = vi.fn((v: Verdict) => setVerdict(v));
  const dispose = render(() => <ReviewDecision value={verdict()} change={change} />, root);
  try {
    const active = () => root.querySelector('[aria-pressed="true"]')?.textContent;
    const buttons = root.querySelectorAll("button");
    expect(active()).toBe("Pending");
    buttons[2].click();
    expect(active()).toBe("Relevant");
    buttons[2].click();
    expect(change).toHaveBeenCalledTimes(1);
    buttons[0].click();
    expect(active()).toBe("Pending");
    setVerdict("Reviewed");
    expect(active()).toBe("Reviewed");
  } finally {
    dispose();
    root.remove();
  }
});
