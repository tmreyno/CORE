import { describe, expect, it, vi } from "vitest";
import { confirmUnsavedChanges } from "@/app/hooks/useCloseConfirmation";
import { createProjectCloser } from "./createProjectCloser";
import { useProjectCloseModal } from "./useProjectCloseModal";

vi.mock("@/app/hooks/useCloseConfirmation", () => ({ confirmUnsavedChanges: vi.fn() }));

function setup() {
  const closeUi = useProjectCloseModal();
  const projectManager = {
    hasProject: () => true,
    modified: () => true,
    projectPath: () => "/case/example.cffx",
    saveProject: vi.fn(async () => ({ success: true })),
    clearProject: vi.fn(async () => ({ success: true })),
  };
  const releaseWorkspace = vi.fn();
  const setShowWelcomeModal = vi.fn();
  const toast = { success: vi.fn(), warning: vi.fn() };
  const getSaveOptions = () => ({ rootPath: "/case", hashHistory: new Map() });
  const close = createProjectCloser({
    projectManager, getSaveOptions, closeUi, releaseWorkspace, setShowWelcomeModal, toast,
  });
  return { close, closeUi, projectManager, releaseWorkspace, setShowWelcomeModal, toast };
}

describe("closing a project from the application shell", () => {
  it("keeps the active case when switching is cancelled", async () => {
    const { close, closeUi, projectManager, releaseWorkspace } = setup();
    vi.mocked(confirmUnsavedChanges).mockResolvedValueOnce("cancel");
    expect(await close("switch-project")).toBe(false);
    expect(projectManager.saveProject).not.toHaveBeenCalled();
    expect(projectManager.clearProject).not.toHaveBeenCalled();
    expect(releaseWorkspace).not.toHaveBeenCalled();
    expect(closeUi.projectCloseModal().show).toBe(false);
  });

  it("leaves the workspace and database open on save failure", async () => {
    const { close, closeUi, projectManager, releaseWorkspace } = setup();
    vi.mocked(confirmUnsavedChanges).mockResolvedValueOnce("save");
    projectManager.saveProject.mockResolvedValueOnce({ success: false });
    expect(await close("new-project")).toBe(false);
    expect(closeUi.projectCloseModal().steps[0]).toMatchObject({ id: "save-project", status: "failed" });
    expect(projectManager.clearProject).not.toHaveBeenCalled();
    expect(releaseWorkspace).not.toHaveBeenCalled();
  });

  it("shows a close failure without clearing the workspace after discard", async () => {
    const { close, closeUi, projectManager, releaseWorkspace } = setup();
    vi.mocked(confirmUnsavedChanges).mockResolvedValueOnce("discard");
    projectManager.clearProject.mockRejectedValueOnce(new Error("Database busy"));
    expect(await close("close-project")).toBe(false);
    expect(closeUi.projectCloseModal()).toMatchObject({ show: true, error: "Database busy" });
    expect(closeUi.projectCloseModal().steps[0].status).toBe("skipped");
    expect(projectManager.saveProject).not.toHaveBeenCalled();
    expect(releaseWorkspace).not.toHaveBeenCalled();
  });

  it("waits for persistence before releasing tabs and returning to welcome", async () => {
    const { close, closeUi, projectManager, releaseWorkspace, setShowWelcomeModal } = setup();
    vi.mocked(confirmUnsavedChanges).mockResolvedValueOnce("save");
    projectManager.clearProject.mockImplementationOnce(async () => {
      expect(projectManager.saveProject).toHaveBeenCalledWith(
        expect.objectContaining({ rootPath: "/case" }), "/case/example.cffx",
      );
      expect(closeUi.projectCloseModal().steps.map(step => step.id)).toEqual([
        "save-project", "end-session", "flush-db-sync", "checkpoint-db", "close-db", "clear-state",
      ]);
      expect(closeUi.projectCloseModal().steps[0].status).toBe("completed");
      expect(releaseWorkspace).not.toHaveBeenCalled();
      return { success: true };
    });
    expect(await close("close-project")).toBe(true);
    expect(releaseWorkspace).toHaveBeenCalledOnce();
    expect(closeUi.projectCloseModal().show).toBe(false);
    expect(setShowWelcomeModal).toHaveBeenCalledWith(true);
  });

  it("skips saving an unchanged case and warns when writes were still in progress", async () => {
    const { close, projectManager, setShowWelcomeModal, toast } = setup();
    projectManager.modified = () => false;
    projectManager.clearProject.mockImplementationOnce(async () => ({ success: true, flushTimedOut: true }));
    expect(await close("switch-project")).toBe(true);
    expect(projectManager.saveProject).not.toHaveBeenCalled();
    expect(toast.warning).toHaveBeenCalledOnce();
    expect(setShowWelcomeModal).not.toHaveBeenCalled();
  });
});
