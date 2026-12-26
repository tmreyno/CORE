import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { requestVerifiedExport, VerifiedExportDialog } from "./VerifiedExport";
import type { VfsEntry } from "../../types/vfs";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: class {} }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
const file: VfsEntry = {
  name: "file",
  path: "/Partition1/file",
  isDir: false,
  size: 1,
  ntfs: {
    record: 42,
    sequence: 1,
    referenceCount: 1,
    namespace: 0,
    standardInformation: null,
    fileName: null,
    reparsePoint: false,
    streams: ["", "Δstream"].map((name) => ({ name, size: 1, resident: true, allocatedBytes: null })),
  },
};
let dispose: () => void;
const button = (label: string) =>
  Array.from(document.querySelectorAll<HTMLButtonElement>("dialog button")).find(
    (b) => b.textContent === label,
  )!;
const phase = () => document.querySelector("dialog")?.dataset.exportPhase;
function launch() {
  dispose = render(() => <VerifiedExportDialog />, document.body);
}
function start() {
  launch();
  requestVerifiedExport("/image.E01", file);
  const dir = document.querySelector("dialog input") as HTMLInputElement;
  dir.value = "/output";
  dir.dispatchEvent(new Event("input", { bubbles: true }));
  const stream = document.querySelector("dialog select") as HTMLSelectElement;
  stream.value = "sΔstream";
  stream.dispatchEvent(new Event("change", { bubbles: true }));
  button("Export and verify").click();
}
describe("verified desktop export", () => {
  beforeEach(() => {
    invoke.mockReset();
    const store = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (k: string) => store.get(k),
      setItem: (k: string, v: string) => store.set(k, v),
      removeItem: (k: string) => store.delete(k),
    });
    HTMLDialogElement.prototype.showModal = function () {
      this.open = true;
    };
    HTMLDialogElement.prototype.close = function () {
      this.open = false;
      this.dispatchEvent(new Event("close"));
    };
  });
  afterEach(() => {
    document.querySelector("dialog")?.close();
    dispose();
    vi.unstubAllGlobals();
  });
  it("passes the exact named stream and requires a digest", async () => {
    invoke.mockResolvedValueOnce({
      entries: 1,
      streams: 1,
      bytes: 1,
      directory: "/output/core-export-test",
      manifestSha256: "a".repeat(64),
    });
    start();
    expect(invoke).toHaveBeenCalledWith(
      "vfs_export_verified",
      expect.objectContaining({ stream: "Δstream", root: file.path }),
    );
    await vi.waitFor(() => expect(phase()).toBe("verified"));
    expect(document.querySelector("code")?.textContent).toBe("a".repeat(64));
  });
  it("cannot mark a result with no digest verified", async () => {
    invoke.mockResolvedValueOnce({ manifestSha256: null });
    start();
    await vi.waitFor(() => expect(phase()).toBe("failed"));
  });
  it("waits for the worker to acknowledge cancellation", async () => {
    let fail!: (e: string) => void;
    invoke
      .mockReturnValueOnce(
        new Promise((_, reject) => {
          fail = reject;
        }),
      )
      .mockResolvedValueOnce(true);
    start();
    button("Cancel export").click();
    expect(phase()).toBe("cancelling");
    expect(invoke.mock.calls[1][1].operationId).toBe(invoke.mock.calls[0][1].operationId);
    fail("Export cancelled");
    await vi.waitFor(() => expect(phase()).toBe("cancelled"));
  });
  it.each(["incomplete", "complete", "unknown"])(
    "reports %s on restart without claiming verification",
    async (state) => {
      localStorage.setItem("core.pendingNtfsExport", "/output/core-export-test");
      invoke.mockResolvedValueOnce(state);
      launch();
      await vi.waitFor(() => expect(phase()).toBe(state));
      expect(document.querySelector("code")).toBeNull();
    },
  );
});
