import { describe, it, expect, vi } from "vitest";
import { createEmptySession } from "../../types/acquisitionSession";
import { mockInvoke } from "../../__tests__/setup";
import { useAcquisitionSession } from "./useAcquisitionSession";

vi.mock("../../utils/platform", () => ({ isTauri: true }));
vi.mock("@/features/settings/components/preferences", () => ({ addRecentProject: vi.fn() }));

const manifest = { path: "/case/image.core-manifest.json", acquisitionId: "id",
  segmentCount: 2, sha256: "a".repeat(64), readback: "verified" as const };

function fixture() {
  const s = createEmptySession({ caseNumber: "1", examiner: "test",
    sessionFilePath: "/case/session.json", outputFolder: "/case" });
  s.acquisitions.push({ id: "one", type: "e01", outputPath: "/case/image.Ex01",
    status: "completed", verified: true, manifest, sources: ["src"], format: "Ex01",
    totalBytes: 2048, compressed: false, startedAt: s.createdAt });
  return s;
}

describe("session manifest checks", () => {
  it("clears saved verification until the matching receipt is checked", async () => {
    const manager = useAcquisitionSession();
    mockInvoke.mockResolvedValueOnce(manifest);
    manager.loadParsed(fixture(), "/case/session.json");
    expect(manager.session()?.acquisitions[0].verified).toBe(false);
    await vi.waitFor(() => expect(manager.session()?.acquisitions[0].verified).toBe(true));
    manager.close();
  });

  it("preserves a failed recheck as unverified", async () => {
    const manager = useAcquisitionSession();
    mockInvoke.mockRejectedValueOnce(new Error("Segment changed"));
    manager.loadParsed(fixture(), "/case/session.json");
    await vi.waitFor(() => expect(manager.session()?.acquisitions[0].integrityError).toContain("Segment changed"));
    expect(manager.session()?.acquisitions[0].verified).toBe(false);
    manager.close();
  });

  it("discards late success after switching sessions", async () => {
    const manager = useAcquisitionSession();
    mockInvoke.mockResolvedValueOnce(manifest);
    manager.loadParsed(fixture(), "/case/session.json");
    const other = fixture();
    other.acquisitions[0].manifest = undefined;
    manager.loadParsed(other, "/other/session.json");
    await new Promise(resolve => setTimeout(resolve, 10));
    expect(manager.session()?.acquisitions[0].verified).toBe(false);
    manager.close();
  });
});
