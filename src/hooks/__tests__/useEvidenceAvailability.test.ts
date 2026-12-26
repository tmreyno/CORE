import { createRoot, createSignal } from "solid-js";
import { it, expect, vi } from "vitest";
import { mockInvoke } from "../../__tests__/setup";
import { useEvidenceAvailability } from "../useEvidenceAvailability";
import type { DiscoveredFile } from "../../types";

vi.mock("../../utils/platform", () => ({ isTauri: true }));

it("checks external sources, tracks reconnection and ignores late replies from a closed project", async () => {
  const [id, setId] = createSignal<string | undefined>("first");
  const files = ["/case/a.E01", "/usb/b.ad1"].map(
    (path) => ({ path }) as DiscoveredFile,
  );
  const { dispose, health } = createRoot((dispose) => ({
    dispose,
    health: useEvidenceAvailability(
      id,
      () => files,
      () => false,
    ),
  }));
  try {
    mockInvoke.mockImplementation(
      async (_, args) => args.path === "/case/a.E01",
    );
    await health.check();
    expect(health.offline()).toEqual(["/usb/b.ad1"]);
    mockInvoke.mockResolvedValue(true);
    await health.check();
    expect(health.offline()).toEqual([]);
    let done!: (v: boolean) => void;
    mockInvoke.mockImplementationOnce(
      () =>
        new Promise((r) => {
          done = r;
        }),
    );
    const check = health.check();
    setId(undefined);
    done(false);
    await check;
    expect(health.checking()).toBe(false);
    expect(health.offline()).toEqual([]);
  } finally {
    dispose();
  }
});
