import { describe, expect, it, vi } from "vitest";
import { useAcquisitionRunner } from "./useAcquisitionRunner";

const { create, cancel, complete } = vi.hoisted(() => ({
  create: vi.fn(), cancel: vi.fn(), complete: vi.fn(),
}));
vi.mock("../../api/rawExport", () => ({ createRawImage: create, cancelRawExport: cancel }));
vi.mock("../../utils/edition", () => ({ isAcquireEdition: () => true }));
vi.mock("../export/companionHelper", () => ({
  startAcquisitionRecord: () => ({ collectionId: "collection", itemId: "item" }),
  handleAcquisitionComplete: complete,
}));

function setup() {
  vi.clearAllMocks();
  const sessionWriter = { addAcquisition: vi.fn(), updateAcquisition: vi.fn(), addActivity: vi.fn() };
  const runner = useAcquisitionRunner({ destination: () => "/out", sessionWriter });
  runner.addTask("physical", "/source", "first", { format: "raw" });
  return { runner, sessionWriter };
}

describe("acquisition terminal status", () => {
  it("keeps a delayed cancellation on its original task even if the backend resolves", async () => {
    const { runner, sessionWriter } = setup();
    runner.addTask("physical", "/other", "second", { format: "raw" });
    let finish!: () => void;
    let acknowledge!: () => void;
    const ok = { verifiedSha256: "a".repeat(64), bytesWritten: 1024, outputPath: "/out/test.dd" };
    create.mockImplementationOnce(() => new Promise((resolve) => { finish = () => resolve(ok); }));
    create.mockResolvedValueOnce(ok);
    cancel.mockImplementationOnce(() => new Promise<void>((resolve) => { acknowledge = resolve; }));
    const run = runner.start();
    await vi.waitFor(() => expect(create).toHaveBeenCalledTimes(1));
    const cancelling = runner.cancel();
    finish();
    await run;
    acknowledge();
    await cancelling;
    expect(runner.tasks().map(t => t.status)).toEqual(["cancelled", "completed"]);
    expect(complete).toHaveBeenCalledTimes(1);
    expect(sessionWriter.updateAcquisition.mock.calls[0][1]).toMatchObject({ status: "cancelled", verified: false });
  });

  it.each([undefined, "bad"])("rejects a missing or malformed readback digest %s", async (verifiedSha256) => {
    const { runner, sessionWriter } = setup();
    create.mockResolvedValueOnce({ verifiedSha256, bytesWritten: 1024 });
    await runner.start();
    expect(runner.tasks()[0].status).toBe("failed");
    expect(sessionWriter.addAcquisition.mock.calls[0][0]).toMatchObject({ status: "in_progress", verified: false });
    expect(sessionWriter.updateAcquisition.mock.calls[0][1]).toMatchObject({ status: "failed", verified: false });
    expect(complete).not.toHaveBeenCalled();
  });
});
