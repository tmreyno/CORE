import { expect, it, vi } from "vitest";
import { mockInvoke } from "../../../__tests__/setup";
import { createEmptyProject } from "../../../types/project";
import { createProjectIO } from "../useProjectIO";
import { createMarkModified, createProjectState } from "../useProjectState";

vi.mock("../../../utils/platform", () => ({ isTauri: true }));
vi.mock("@/features/settings/components/preferences", () => ({ addRecentProject: vi.fn() }));
vi.mock("../../../utils/telemetry", () => ({ logAuditAction: vi.fn() }));

it("opens the database before publishing a project and drains the session before closing", async () => {
  const path = "/test/case.cffx";
  const project = createEmptyProject("/test", "original", "1.0");
  const order: string[] = [];
  let release!: () => void;
  const opened = new Promise<void>(resolve => { release = resolve; });
  mockInvoke.mockImplementation(async (command: string) => {
    order.push(command);
    if (command === "get_current_username") return "second examiner";
    if (command === "get_app_version") return "2.0";
    if (command === "project_load") return { success: true, project };
    if (command === "project_db_open") return opened;
    if (command === "project_db_get_stats") return {};
  });
  const { signals, setters } = createProjectState();
  const autoSave = { startAutoSave: vi.fn(), stopAutoSave: vi.fn() };
  const io = createProjectIO(
    signals, setters, createMarkModified(signals, setters),
    { logActivity: vi.fn(), flushActivity: vi.fn() }, autoSave,
  );

  const loading = io.loadProject(path);
  await vi.waitFor(() => expect(order).toContain("project_db_open"));
  expect(signals.loading()).toBe(true);
  expect(signals.project()).toBeNull();
  expect(autoSave.startAutoSave).not.toHaveBeenCalled();
  release();
  await expect(loading).resolves.toMatchObject({ project: { project_id: project.project_id } });
  expect(signals.projectPath()).toBe(path);
  expect(signals.modified()).toBe(false);
  expect(signals.project()?.current_user).toBe("second examiner");
  expect(signals.currentSessionId()).toBeTruthy();
  expect(autoSave.startAutoSave).toHaveBeenCalledOnce();

  await expect(io.clearProject()).resolves.toEqual({ success: true, flushTimedOut: false });
  expect(autoSave.stopAutoSave).toHaveBeenCalledOnce();
  expect(signals.project()).toBeNull();
  expect(signals.projectPath()).toBeNull();
  expect(signals.currentSessionId()).toBeNull();
  const sequence = [
    "project_db_open", "project_db_upsert_user", "project_db_upsert_session",
    "project_db_end_session", "project_db_wal_checkpoint", "project_db_close",
  ];
  expect(order.filter(command => sequence.includes(command))).toEqual(sequence);
});
