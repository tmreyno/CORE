import { addRecentProject } from "@/features/settings/components/preferences";
import { describe, expect, it, vi } from "vitest";
import { mockInvoke } from "../../../__tests__/setup";
import { dbSync } from "../useProjectDbSync";
import { save } from "@tauri-apps/plugin-dialog";
import { createProjectIO } from "../useProjectIO";
import type {
  ActivityLogger,
  BuildProjectOptions,
  ProjectStateSetters,
  ProjectStateSignals,
} from "../types";

vi.mock("../../../utils/platform", () => ({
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
    setters, logger,
  };
}

describe("Project I/O save serialization", () => {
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
