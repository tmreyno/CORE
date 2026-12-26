import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { expect, it, vi } from "vitest";
import { RunningJobs } from "./RunningJobs";
import type { SearchIndexTask } from "@/features/search/components/IndexControls";

it("preserves the keyboard target across progress updates and shows stopped coverage", () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const [progress, setProgress] = createSignal(10);
  const [active, setActive] = createSignal(true);
  const control = vi.fn();
  const retry = vi.fn();
  const index = {
    indexing: active,
    indexProgress: () => ({ phase: progress() === 100 ? "committing" : "extractingContent" }),
    paused: () => false,
    stopping: () => false,
    changing: () => false,
    opening: () => false,
    controlError: () => "",
    indexError: () => (active() ? "" : "Incomplete index"),
    control,
    retry,
  } as unknown as SearchIndexTask;
  const dispose = render(
    () => (
      <RunningJobs
        index={index}
        jobs={
          active()
            ? [{ id: "search-index", label: "Indexing", progress: progress() }]
            : []
        }
      />
    ),
    host,
  );
  try {
    const pause = host.querySelector("button")!;
    pause.focus();
    setProgress(42);
    expect(host.textContent).toContain("42%");
    expect(document.activeElement).toBe(pause);
    pause.click();
    expect(control).toHaveBeenCalledWith("pause");
    setProgress(100);
    expect(pause.disabled).toBe(true);
    const stop = Array.from(host.querySelectorAll("button")).find(button => button.textContent === "Stop indexing")!;
    expect(stop.disabled).toBe(true);
    stop.click();
    expect(control).toHaveBeenCalledOnce();
    setActive(false);
    expect(host.textContent).toContain("Incomplete index");
    host.querySelector("button")!.click();
    expect(retry).toHaveBeenCalledOnce();
  } finally {
    dispose();
    host.remove();
  }
});
