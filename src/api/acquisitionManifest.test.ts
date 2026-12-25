import { describe, expect, it } from "vitest";
import { mockInvoke } from "../__tests__/setup";
import { requireManifest, recheckManifest } from "./acquisitionManifest";

const receipt = {
  path: "/tmp/test.core-manifest.json", sha256: "a".repeat(64),
  acquisitionId: "test", segmentCount: 2, readback: "verified" as const,
};

describe("physical acquisition receipts", () => {
  it("rejects missing, skipped, compromised and inconsistent receipts", () => {
    expect(() => requireManifest(undefined, true)).toThrow();
    expect(() => requireManifest({ ...receipt, readback: "skipped" }, true)).toThrow();
    expect(() => requireManifest({ ...receipt, readback: "compromised" }, false)).toThrow();
    expect(() => requireManifest({ ...receipt, segmentCount: 0 }, true)).toThrow();
    expect(() => requireManifest(receipt, false)).toThrow();
  });

  it("rejects a changed digest even with a positive native result", async () => {
    mockInvoke.mockResolvedValueOnce(receipt);
    await expect(recheckManifest(receipt.path, "b".repeat(64))).rejects.toThrow("digest differs");
  });

  it("delegates an empty digest to the native project lookup", async () => {
    mockInvoke.mockResolvedValueOnce(receipt);
    await expect(recheckManifest(receipt.path)).resolves.toEqual(receipt);
    expect(mockInvoke).toHaveBeenCalledWith("recheck_acquisition_manifest", {
      path: receipt.path, expectedSha256: "",
    });
  });
});
