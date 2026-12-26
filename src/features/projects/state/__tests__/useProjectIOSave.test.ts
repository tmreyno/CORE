import { addRecentProject } from "@/features/settings/components/preferences";
import { describe, expect, it, vi } from "vitest";
import { mockInvoke } from "@/__tests__/setup";
import { dbSync } from "../../api/useProjectDbSync";
import { save } from "@tauri-apps/plugin-dialog";
import { createProjectIO } from "../useProjectIO";
import type {
  ActivityLogger,
  BuildProjectOptions,
  ProjectStateSetters,
  ProjectStateSignals,
} from "../types";

vi.mock("@/utils/platform", () => ({
  isTauri: true,
}));

vi.mock("@/features/settings/components/preferences", () => ({
  addRecentProject: vi.fn(),
}));

function makeProjectIO(projectPath: string | null = null) {
  const signals: ProjectStateSignals = {
    project: () => null,
    projectPath: () => projectPath,
    modified: () => false,
    error: () => null,
    loading: () => false,
    currentUser: () => "Desktop Examiner",
    currentSessionId: () => null,
    autoSaveEnabled: () => false,
    lastAutoSave: () => null,
  };

  const setters: ProjectStateSetters = {
    setProject: vi.fn(),
    setProjectPath: vi.fn(),
    setModified: vi.fn(),
    setError: vi.fn(),
    setLoading: vi.fn(),
    setCurrentUser: vi.fn(),
    setCurrentSessionId: vi.fn(),
    setAutoSaveEnabled: vi.fn(),
    setLastAutoSave: vi.fn(),
  };

  const logger: ActivityLogger = {
    logActivity: vi.fn(),
    flushActivity: vi.fn(),
  };

  const autoSave = {
    startAutoSave: vi.fn(),
    stopAutoSave: vi.fn(),
  };

  return {
    io: createProjectIO(signals, setters, vi.fn(), logger, autoSave),
    setters, logger, signals,
  };
}

describe("Project I/O save serialization", () => {
  it("does not backdate verification to a stored digest or promote historical matches", async () => {
    const { io } = makeProjectIO();
    const path = "/case/drive.E01";
    const digest = "a".repeat(64);
    const computed = new Date("2026-02-16T10:00:00Z");
    const row = { hash: digest, verified_against: digest, algorithm: "SHA-256", verified: true, timestamp: computed };
    mockInvoke.mockImplementation(async (cmd: string) => cmd === "project_save"
      ? { success: true, path: "/case/seed.cffx" } : "0.1.112");
    const result = await io.saveProject({
      rootPath: "/case",
      hashHistory: new Map([[path, [
        { ...row, source: "stored", comparison_source: "stored", timestamp: new Date(0) },
        { ...row, source: "computed", comparison_source: "history" },
        { ...row, source: "verified", comparison_source: "stored" },
        { ...row, source: "verified", comparison_source: "stored", verified: false, verified_against: "b".repeat(64) },
        { ...row, source: "verified", comparison_source: "stored", verified_against: undefined },
        { ...row, source: "stored", recorded: { computed_at: "1970-01-01T00:00:00.000Z", timestamp_recorded: false } },
        { ...row, source: "stored", recorded: { computed_at: "1970-01-01T00:00:00.000Z", timestamp_recorded: true } },
        { ...row, source: "stored", recorded: { computed_at: "2026-12-25 6:8:3", timestamp_recorded: true } },
      ]]]),
      evidenceCache: {
        discoveredFiles: [], fileInfoMap: new Map(),
        fileHashMap: new Map([[path, { algorithm: row.algorithm, hash: digest, verified: true,
          verifiedAgainst: digest, comparisonSource: "stored" }]]),
      },
    }, "/case/seed.cffx");
    expect(result.success).toBe(true);
    const call = mockInvoke.mock.calls.find(([command]) => command === "project_save");
    const hashes = call?.[1].project.hash_history.files[path];
    expect(hashes[0].source).toBe("stored");
    expect(hashes[0]).toMatchObject({ computed_at: "", timestamp_recorded: false });
    expect(hashes[5]).toMatchObject({ computed_at: "1970-01-01T00:00:00.000Z", timestamp_recorded: false });
    expect(hashes[6]).toMatchObject({ computed_at: "1970-01-01T00:00:00.000Z", timestamp_recorded: true });
    expect(hashes[7]).toMatchObject({ computed_at: "2026-12-25 6:8:3", timestamp_recorded: true });
    expect(hashes[1].source).toBe("computed");
    expect(hashes[1].comparison_source).toBe("history");
    expect(hashes[2].source).toBe("verified");
    expect(hashes[2].comparison_source).toBe("stored");
    expect(hashes[3].source).toBe("computed");
    expect(hashes[3].verification.result).toBe("mismatch");
    expect(hashes[4].source).toBeUndefined();
    expect(hashes[4].verification).toBeUndefined();
    const { computed_at, verified } = call?.[1].project.evidence_cache.computed_hashes[path];
    expect(computed_at).toBe("");
    expect(verified).toBeUndefined();
    expect(hashes[0].verification).toBeUndefined();
    expect(hashes[1].verification).toBeUndefined();
    expect(hashes[2].verification).toEqual({
      result: "match", verified_against: digest, verified_at: computed.toISOString(),
    });
  });

  it("persists center entry tab metadata used by evidence engines", async () => {
    const { io } = makeProjectIO();
    mockInvoke.mockImplementation((command: string) => {
      if (command === "get_app_version") return Promise.resolve("0.1.112");
      if (command === "project_save") {
        return Promise.resolve({ success: true, path: "/cases/seed.cffx" });
      }
      return Promise.resolve(undefined);
    });

    const options: BuildProjectOptions = {
      rootPath: "/cases/1827-1001/1.Evidence",
      centerTabs: [
        {
          id: "entry:/Users/terry/Documents/report.pdf",
          type: "entry",
          title: "report.pdf",
          subtitle: "export.AD1",
          entry: {
            containerPath: "/cases/1827-1001/1.Evidence/export.AD1",
            entryPath: "/Users/terry/Documents/report.pdf",
            name: "report.pdf",
            size: 4096,
            isDir: false,
            isVfsEntry: false,
            isArchiveEntry: false,
            containerType: "ad1",
            dataAddr: 8192,
            itemAddr: 4096,
            compressedSize: 2048,
            dataEndAddr: 10240,
            metadataAddr: 12288,
            firstChildAddr: null,
          },
        },
      ],
      activeTabId: "entry:/Users/terry/Documents/report.pdf",
      viewMode: "document",
      hashHistory: new Map(),
      processedDatabases: [],
      selectedProcessedDb: null,
    };

    await expect(io.saveProject(options, "/cases/seed.cffx")).resolves.toEqual({
      success: true,
      path: "/cases/seed.cffx",
    });

    expect(addRecentProject).toHaveBeenCalledWith("/cases/seed.cffx", expect.any(String));
    expect(mockInvoke).toHaveBeenCalledWith(
      "project_save",
      expect.objectContaining({
        path: "/cases/seed.cffx",
        project: expect.objectContaining({
          tabs: [
            expect.objectContaining({
              entry_size: 4096,
              entry_is_dir: false,
              entry_is_vfs_entry: false,
              entry_is_archive_entry: false,
              entry_container_type: "ad1",
              entry_data_addr: 8192,
              entry_item_addr: 4096,
              entry_compressed_size: 2048,
              entry_data_end_addr: 10240,
              entry_metadata_addr: 12288,
              entry_first_child_addr: null,
            }),
          ],
        }),
      }),
    );
  });
});

describe("Save As database handoff", () => {
  const options: BuildProjectOptions = { rootPath: "/cases/evidence", hashHistory: new Map() };
  const original = "/cases/first.cffx";
  const copy = "/cases/second.cffx";

  it("waits for pending writes and changes the active path only after the paired save", async () => {
    const { io, setters, logger } = makeProjectIO(original);
    let finishWrite!: () => void;
    const write = new Promise<void>(resolve => { finishWrite = resolve; });
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === "project_db_end_session") return write;
      if (cmd === "project_save") {
        expect(setters.setProjectPath).not.toHaveBeenCalled();
        return { success: true, path: copy };
      }
      return "0.1.120";
    });
    dbSync.endSession("old-session");
    const flush = vi.spyOn(dbSync, "flushPendingWrites");
    try {
      const saving = io.saveProject(options, copy);
      await vi.waitFor(() => expect(flush).toHaveBeenCalled());
      expect(logger.flushActivity).toHaveBeenCalled();
      expect(mockInvoke).not.toHaveBeenCalledWith("project_save", expect.anything());
      expect(setters.setProjectPath).not.toHaveBeenCalled();
      await expect(io.saveProject(options, original)).resolves.toMatchObject({
        success: false, error: expect.stringMatching(/in progress/i),
      });
      finishWrite();
      await expect(saving).resolves.toMatchObject({ success: true });
      expect(mockInvoke).toHaveBeenCalledWith("project_save", expect.objectContaining({
        sourcePath: original, path: copy,
        project: expect.objectContaining({ db_path: "second.ffxdb" }),
      }));
      expect(setters.setProjectPath).toHaveBeenCalledWith(copy);
      expect(addRecentProject).toHaveBeenCalledWith(copy, expect.any(String));
    } finally {
      finishWrite();
      flush.mockRestore();
    }
  });

  it("keeps the current project and unsaved edits when the copy fails", async () => {
    const { io, setters } = makeProjectIO(original);
    vi.mocked(save).mockResolvedValueOnce(copy);
    mockInvoke.mockImplementation(async (command: string) => command === "project_save"
      ? { success: false, error: "Database already exists" }
      : original);
    await expect(io.saveProjectAs(options)).resolves.toEqual({
      success: false, error: "Database already exists",
    });
    expect(mockInvoke).toHaveBeenCalledWith("project_save", expect.objectContaining({
      sourcePath: original, path: copy,
    }));
    expect(setters.setProjectPath).not.toHaveBeenCalled();
    expect(addRecentProject).not.toHaveBeenCalled();
    expect(setters.setProject).not.toHaveBeenCalled();
    expect(setters.setModified).not.toHaveBeenCalled();
  });

  it("aborts before saving if database writes are still outstanding", async () => {
    const { io, setters } = makeProjectIO(original);
    const flush = vi.spyOn(dbSync, "flushPendingWrites")
      .mockResolvedValueOnce({ timedOut: true, pendingCount: 1 });
    try {
      const result = await io.saveProject(options, copy);
      expect(result.success).toBe(false);
      expect(result.error).toMatch(/pending/i);
      expect(mockInvoke).not.toHaveBeenCalledWith("project_save", expect.anything());
      expect(setters.setProjectPath).not.toHaveBeenCalled();
    } finally {
      flush.mockRestore();
    }
  });

  it("uses the ordinary save path for a same-location save", async () => {
    const { io } = makeProjectIO(original);
    mockInvoke.mockImplementation(async () => ({ success: true, path: original }));
    await expect(io.saveProject(options, original)).resolves.toMatchObject({ success: true });
    const request = mockInvoke.mock.calls.find(([cmd]) => cmd === "project_save");
    expect(request?.[1]).not.toHaveProperty("sourcePath");
  });
});

describe("First project save and audit routing", () => {
  const path = "/case/new.cffx";
  const options: BuildProjectOptions = { rootPath: "/case", hashHistory: new Map() };

  it("waits for the paired database before recording the initial save", async () => {
    const { io, logger } = makeProjectIO();
    const order: string[] = [];
    vi.mocked(logger.logActivity).mockImplementation((_category, action) => { order.push(action); });
    mockInvoke.mockImplementation(async (cmd, args) => {
      if (cmd === "project_save") {
        order.push("snapshot");
        return { success: true, path };
      }
      if (cmd === "project_db_open") {
        expect(args).toEqual({ cffxPath: path, expectedProjectId: expect.any(String), expectedGeneration: expect.any(String) });
        await Promise.resolve();
        order.push("paired");
      }
      return "0.1.126";
    });
    await expect(io.saveProject(options, path)).resolves.toMatchObject({ success: true });
    expect(order).toEqual(["snapshot", "paired", "save"]);
  });

  it("reports the partial first save if the database is unavailable", async () => {
    const { io, logger, setters } = makeProjectIO();
    mockInvoke.mockImplementation(async cmd => {
      if (cmd === "project_save") return { success: true, path };
      if (cmd === "project_db_open") throw new Error("write denied");
      return "0.1.126";
    });
    await expect(io.saveProject(options, path)).resolves.toMatchObject({
      success: false, path, error: expect.stringContaining("write denied"),
    });
    expect(logger.logActivity).not.toHaveBeenCalled();
    expect(setters.setProjectPath).not.toHaveBeenCalled();
    expect(setters.setModified).not.toHaveBeenCalledWith(false);
  });

  it.each([path, "/case/copy.cffx"])("keeps the native database handoff when saving an existing case to %s", async dest => {
    const { io, logger } = makeProjectIO(path);
    mockInvoke.mockImplementation(async cmd => cmd === "project_save"
      ? { success: true, path: dest } : "0.1.126");
    await expect(io.saveProject(options, dest)).resolves.toMatchObject({ success: true });
    expect(mockInvoke.mock.calls.some(([cmd]) => cmd === "project_db_open")).toBe(false);
    expect(logger.logActivity).toHaveBeenCalledTimes(1);
  });
});

describe("in-flight save ownership", () => {
  const path = "/case/one.cffx";
  it("keeps edits made while a snapshot is being written and advances its save generation", async () => {
    const { io, setters, signals } = makeProjectIO(path);
    mockInvoke.mockResolvedValue("0.1.126");
    const seed = await io.createProject("/case");
    vi.mocked(setters.setModified).mockClear();
    let live = seed;
    signals.project = () => live;
    let token: string | undefined;
    mockInvoke.mockImplementation(async (cmd, args) => {
      if (cmd !== "project_save") return "0.1.126";
      token = args.project.custom_data.annotation_generation;
      live = { ...live, name: "Changed while saving" };
      return { success: true, path };
    });
    expect((await io.saveProject({ rootPath: "/case", hashHistory: new Map() }, path)).success).toBe(false);
    expect(token).toBeTruthy();
    expect(token).not.toBe(seed.custom_data?.annotation_generation);
    expect(setters.setProject).toHaveBeenCalledWith(expect.objectContaining({
      name: live.name, custom_data: expect.objectContaining({ annotation_generation: token }),
    }));
    expect(setters.setModified).toHaveBeenCalledWith(true);
  });

  it("rejects late success for a different session at the same path", async () => {
    const { io, logger, setters, signals } = makeProjectIO(path);
    mockInvoke.mockImplementation(async cmd => {
      if (cmd !== "project_save") return "0.1.126";
      signals.currentSessionId = () => "replacement";
      return { success: true, path };
    });
    expect((await io.saveProject({ rootPath: "/case", hashHistory: new Map() }, path)).success).toBe(false);
    expect(setters.setModified).not.toHaveBeenCalled();
    expect(setters.setProject).not.toHaveBeenCalled();
    expect(logger.logActivity).not.toHaveBeenCalled();
  });
});

it("keeps the case open on a drain timeout or failed native close", async () => {
  const { io, setters } = makeProjectIO("/case/demo.cffx");
  const flush = vi.spyOn(dbSync, "flushPendingWrites").mockResolvedValueOnce({ pendingCount: 1, timedOut: true });
  try {
    await expect(io.clearProject()).resolves.toMatchObject({ success: false, flushTimedOut: true });
    expect(setters.setCurrentSessionId).not.toHaveBeenCalled();
    expect(mockInvoke).not.toHaveBeenCalledWith("project_db_close");
    mockInvoke.mockImplementation(async cmd => {
      if (cmd === "project_db_close") throw new Error("close failed");
    });
    await expect(io.clearProject()).resolves.toMatchObject({ success: false, error: "close failed" });
    expect(setters.setProject).not.toHaveBeenCalledWith(null);
  } finally {
    flush.mockRestore();
  }
});
