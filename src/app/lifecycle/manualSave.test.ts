import { expect, it, vi } from "vitest";
import { createManualSave } from "./manualSave";

it("shares an in-flight guard across menu and keyboard saves within one window", async () => {
  const firstWindow = createManualSave();
  const secondWindow = createManualSave();
  let finish!: () => void;
  const pending = new Promise<void>(resolve => { finish = resolve; });
  const menu = vi.fn(() => pending);
  const keyboard = vi.fn(async () => undefined);

  const save = firstWindow.run(menu);
  expect(firstWindow.pending()).toBe(true);
  await firstWindow.run(keyboard);
  expect(keyboard).not.toHaveBeenCalled();
  await secondWindow.run(keyboard);
  expect(keyboard).toHaveBeenCalledOnce();
  finish();
  await save;
  expect(firstWindow.pending()).toBe(false);
  await firstWindow.run(keyboard);
  expect(keyboard).toHaveBeenCalledTimes(2);
});

it("releases the guard when saving fails", async () => {
  const save = createManualSave();
  await expect(save.run(async () => { throw new Error("Disk full"); })).rejects.toThrow("Disk full");
  expect(save.pending()).toBe(false);
  const retry = vi.fn(async () => undefined);
  await save.run(retry);
  expect(retry).toHaveBeenCalledOnce();
});
