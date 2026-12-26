import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { requestVerifiedExport, VerifiedExportDialog } from "./VerifiedExport";
import { registerNtfsProject } from "../../hooks/project/ntfsExport";
import { createEmptyProject, type FFXProject } from "../../types/project";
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
const releases: (() => void)[] = [];
function bindCase(path = "/case/test.cffx") {
  const owner = { current: createEmptyProject("/case", "reviewer", "1") as FFXProject | null };
  const markModified = vi.fn();
  const release = registerNtfsProject({
    signals: {
      project: () => owner.current,
      projectPath: () => path,
      currentSessionId: () => owner.current?.current_session_id ?? null,
    },
    update: value => { owner.current = typeof value === "function" ? value(owner.current) : value; },
    markModified,
  });
  releases.push(release);
  return { owner, markModified, release };
}

const output = { entries: 1, streams: 1, bytes: 1, directory: "/output/core-export-test", manifestSha256: "a".repeat(64) };
function activity(job: { operationId: string; project: { user: string; projectId: string; sessionId: string } }, status: string) {
  return {
    id: job.operationId, user: job.project.user, category: "export", action: "ntfs_export",
    file_path: "/image.E01::" + file.path, description: "NTFS export " + status, timestamp: new Date().toISOString(),
    details: { operationId: job.operationId, projectId: job.project.projectId, sessionId: job.project.sessionId,
      stream: "Δstream", status, manifestSha256: status === "completed" ? output.manifestSha256 : undefined },
  };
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
    releases.splice(0).forEach(release => release());
    vi.unstubAllGlobals();
  });
  it("mirrors a single committed event for the originating project through the export command", async () => {
    const { owner, markModified } = bindCase();
    invoke.mockImplementationOnce(async (_, args) => ({ ...output, activity: activity(args, "completed") }));
    start();
    await vi.waitFor(() => expect(phase()).toBe("verified"));
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke.mock.calls[0][1].project).toEqual({
      projectId: owner.current!.project_id, sessionId: owner.current!.current_session_id,
      projectPath: "/case/test.cffx", user: "reviewer",
    });
    expect(markModified).toHaveBeenCalledTimes(1);
    expect(owner.current!.activity_log[0].details?.manifestSha256).toBe(output.manifestSha256);
    expect(document.querySelector("[role=alert]")).toBeNull();
  });

  it.each([["failed","Missing destination"],["cancelled","Export cancelled"]])(
    "preserves the terminal %s result with no success digest", async (status, reason) => {
      const { owner } = bindCase();
      invoke.mockImplementationOnce(async (_, args) => { throw { reason, activity: activity(args, status) }; });
      start();
      await vi.waitFor(() => expect(phase()).toBe(status));
      expect(owner.current!.activity_log[0].details?.status).toBe(status);
      expect(document.querySelector("code")).toBeNull();
      expect(document.querySelector("[role=alert]")).toBeNull();
    },
  );

  it("shows an audit failure separately from a verified file", async () => {
    const { markModified } = bindCase();
    invoke.mockResolvedValueOnce({ ...output, auditError: "database unavailable" });
    start();
    await vi.waitFor(() => expect(phase()).toBe("verified"));
    expect(document.querySelector("code")?.textContent).toBe(output.manifestSha256);
    expect(document.querySelector("[role=alert]")?.textContent).toContain("database unavailable");
    expect(markModified).not.toHaveBeenCalled();
  });

  it("reports both errors when the export and database write fail", async () => {
    bindCase();
    invoke.mockRejectedValueOnce({ reason: "write denied", auditError: "database busy" });
    start();
    await vi.waitFor(() => expect(phase()).toBe("failed"));
    expect(document.querySelector("[role=status]")?.textContent).toBe("write denied");
    expect(document.querySelector("[role=alert]")?.textContent).toContain("database busy");
  });

  it("keeps an unconfirmed disconnect separate from a failed native result", async () => {
    const { markModified } = bindCase();
    invoke.mockRejectedValueOnce("disconnected");
    start();
    await vi.waitFor(() => expect(phase()).toBe("unknown"));
    expect(markModified).not.toHaveBeenCalled();
    expect(document.querySelector("[role=alert]")?.textContent).toContain("could not be confirmed");
  });

  it("never attaches a delayed receipt to another session or duplicate project hook", async () => {
    const first = bindCase();
    let finish!: () => void;
    invoke.mockImplementationOnce((_, args) => new Promise(resolve => {
      finish = () => resolve({ ...output, activity: activity(args, "completed") });
    }));
    start();
    first.release();
    const second = bindCase("/case/two.cffx");
    finish();
    await vi.waitFor(() => expect(phase()).toBe("verified"));
    expect(first.markModified).not.toHaveBeenCalled();
    expect(second.markModified).not.toHaveBeenCalled();
    expect(document.querySelector("[role=alert]")?.textContent).toContain("original project");
  });

  it("does not attribute an export to an ambiguous project", async () => {
    bindCase();
    bindCase("/case/other.cffx");
    start();
    expect(invoke).not.toHaveBeenCalled();
    expect(document.querySelector("[role=status]")?.textContent).toContain("Select the source again");
  });

  it("rejects receipt metadata for an unrelated operation", async () => {
    const { markModified } = bindCase();
    invoke.mockImplementationOnce(async (_, args) => ({
      ...output, activity: { ...activity(args, "completed"), id: "not-this-operation" },
    }));
    start();
    await vi.waitFor(() => expect(phase()).toBe("verified"));
    expect(markModified).not.toHaveBeenCalled();
    expect(document.querySelector("[role=alert]")?.textContent).toContain("could not be confirmed");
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
  it.each(["incomplete", "manifest", "unknown", "complete"])(
    "reports %s on restart without claiming verification",
    async (state) => {
      localStorage.setItem("core.pendingNtfsExport", "/output/core-export-test");
      invoke.mockResolvedValueOnce(state);
      launch();
      await vi.waitFor(() => expect(phase()).toBe(state === "complete" ? "unknown" : state));
      const title = document.querySelector("#verified-export-title")?.textContent;
      if (state === "manifest") expect(title).toContain("Verification unconfirmed");
      expect(title).not.toMatch(/completed|verified/i);
      expect(document.querySelector("code")).toBeNull();
    },
  );
});
