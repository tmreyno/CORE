import { describe, expect, it, vi } from "vitest";
import { mockInvoke } from "../../../__tests__/setup";
import { createProjectIO } from "../useProjectIO";
import { createProjectState } from "../useProjectState";
import { createActivityLogger } from "../useActivityLog";
import { dbSync } from "../useProjectDbSync";
import type { FFXProject } from "../../../types/project";

vi.mock("../../../utils/platform", () => ({ isTauri: true }));
vi.mock("../../../components/preferences", () => ({ addRecentProject: vi.fn() }));

const fixture = () => ({
  name: "Synthetic", project_id: "copied-id", settings: { track_activity: true },
  activity_log: [], sessions: [],
} as unknown as FFXProject);

describe("case isolation", () => {
  it("rejects a duplicate open without publishing the rejected project or starting a session", async () => {
    const { signals, setters } = createProjectState();
    const autosave = { startAutoSave: vi.fn(), stopAutoSave: vi.fn() };
    const logger = { logActivity: vi.fn(), flushActivity: vi.fn() };
    const io = createProjectIO(signals, setters, vi.fn(), logger, autosave);
    mockInvoke.mockImplementation(async (command: string) => {
      if (command === "project_load") return { success: true, project: fixture() };
      if (command === "project_db_open") throw new Error("already open");
    });
    const first = io.loadProject("/A.cffx");
    const second = await io.loadProject("/B.cffx");
    expect(second.project).toBeNull();
    expect(await first).toMatchObject({ project: null, error: "already open" });
    expect(signals.project()).toBeNull();
    expect(signals.projectPath()).toBeNull();
    expect(signals.currentSessionId()).toBeNull();
    expect(signals.loading()).toBe(false);
    expect(logger.logActivity).not.toHaveBeenCalled();
    expect(autosave.startAutoSave).not.toHaveBeenCalled();
  });

  it.each(["file", "session", "examiner"])("discards the old activity batch on a %s change", change => {
    const { signals, setters } = createProjectState();
    const logger = createActivityLogger(signals, setters, vi.fn());
    const insert = vi.spyOn(dbSync, "insertActivity").mockImplementation(() => undefined);
    try {
      setters.setProject(fixture());
      setters.setProjectPath("/A.cffx");
      setters.setCurrentSessionId("session-a");
      setters.setCurrentUser("Examiner A");
      logger.logActivity("project", "load", "First");
      if (change === "file") setters.setProjectPath("/B.cffx");
      if (change === "session") setters.setCurrentSessionId("session-b");
      if (change === "examiner") setters.setCurrentUser("Examiner B");
      setters.setProject(fixture());
      logger.logActivity("project", "load", "Second");
      logger.flushActivity();
      expect(signals.project()?.activity_log.map(item => item.description)).toEqual(["Second"]);
      expect(insert).toHaveBeenCalledTimes(2);
      logger.logActivity("project", "load", "Third");
      setters.setCurrentSessionId("a new session");
      logger.flushActivity();
      expect(signals.project()?.activity_log.map(item => item.description)).toEqual(["Second"]);
    } finally {
      insert.mockRestore();
    }
  });
});
