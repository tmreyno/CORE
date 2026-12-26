import { expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { createSignal } from "solid-js";
import { AutoSaveIndicator } from "./AutoSaveIndicator";
import type { AutoSaveStatus } from "./types";

it("saves modified work without changing autosave and blocks clicks while saving", () => {
  const [status, setStatus] = createSignal<AutoSaveStatus>("modified");
  const onSave = vi.fn();
  const onToggle = vi.fn();
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() =>
    <AutoSaveIndicator status={status()} enabled onSave={onSave} onToggle={onToggle} />, root);
  try {
    const button = root.querySelector("button")!;
    button.click();
    expect(onSave).toHaveBeenCalledOnce();
    expect(onToggle).not.toHaveBeenCalled();
    setStatus("saving");
    expect(button.disabled).toBe(true);
    button.click();
    setStatus("saved");
    button.click();
    expect(onToggle).toHaveBeenCalledOnce();
    expect(onSave).toHaveBeenCalledOnce();
  } finally {
    dispose();
    root.remove();
  }
});
