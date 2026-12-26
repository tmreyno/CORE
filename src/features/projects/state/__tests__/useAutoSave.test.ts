import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createAutoSaveManager } from "../useAutoSave";
import type { ProjectStateSignals, ProjectStateSetters } from "../types";

vi.mock("@/features/settings/components/preferences", () => ({ getPreference: () => true }));

describe("autosave lifecycle", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  function setup() {
    const state = { session: "s1", loading: false, enabled: true, path: "/one.cffx" };
    const signals = {
      modified: () => true, loading: () => state.loading, projectPath: () => state.path,
      currentSessionId: () => state.session, autoSaveEnabled: () => state.enabled,
      project: () => ({ project_id: "one", settings: { auto_save: true, auto_save_interval: 500 } }),
    } as unknown as ProjectStateSignals;
    const manager = createAutoSaveManager(signals, {} as ProjectStateSetters);
    const callback = vi.fn(async () => {});
    manager.setAutoSaveCallback(callback);
    manager.startAutoSave();
    return { manager, state, callback };
  }

  it.each(["stop", "disabled", "loading", "session", "path"])("drops queued saves on %s", async (kind) => {
    const { state, manager, callback } = setup();
    await vi.advanceTimersByTimeAsync(550);
    if (kind === "stop") manager.stopAutoSave();
    if (kind === "disabled") state.enabled = false;
    if (kind === "loading") state.loading = true;
    if (kind === "session") state.session = "s2";
    if (kind === "path") state.path = "/two.cffx";
    await vi.advanceTimersByTimeAsync(2100);
    expect(callback).not.toHaveBeenCalled();
    manager.cleanup();
  });

  it("bounds the delay for short intervals and prevents overlap", async () => {
    const { manager, callback } = setup();
    let finish!: () => void;
    callback.mockImplementationOnce(() => new Promise<void>(resolve => { finish = resolve; }));
    await vi.advanceTimersByTimeAsync(9000);
    expect(callback).toHaveBeenCalledTimes(1);
    finish();
    await vi.advanceTimersByTimeAsync(2600);
    expect(callback).toHaveBeenCalledTimes(2);
    manager.cleanup();
  });
});
