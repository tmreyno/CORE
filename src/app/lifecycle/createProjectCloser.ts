// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { confirmUnsavedChanges } from "@/app/hooks/useCloseConfirmation";
import { isFullEdition } from "@/utils/edition";
import { getBasename } from "@/utils/pathUtils";
import type { AppServices } from "@/app/useAppServices";
import type { CloseWorkflowReason, ProjectCloseModal } from "@/app/lifecycle/useProjectCloseModal";

type CloseProjectManager = Pick<AppServices["projectManager"],
  "hasProject" | "modified" | "saveProject" | "projectPath" | "clearProject">;

/** Keep the workspace mounted until save, session close and database cleanup succeed. */
export function createProjectCloser({
  projectManager, closeUi, getSaveOptions, releaseWorkspace, setShowWelcomeModal, toast,
}: {
  projectManager: CloseProjectManager;
  closeUi: ProjectCloseModal;
  getSaveOptions: () => Parameters<CloseProjectManager["saveProject"]>[0] | null;
  releaseWorkspace: () => void;
  setShowWelcomeModal: (show: boolean) => void;
  toast: Pick<AppServices["toast"], "warning" | "success">;
}) {
  const {
    startProjectCloseModal, updateProjectCloseStep, setProjectCloseModal, finishProjectCloseModal,
  } = closeUi;

  return async (reason: CloseWorkflowReason): Promise<boolean> => {
    if (!projectManager.hasProject()) {
      return true;
    }

    const hasUnsavedChanges = projectManager.modified();
    let shouldSave = false;

    if (hasUnsavedChanges) {
      const decision = await confirmUnsavedChanges({
        title: "Save Project Before Closing?",
        message: "The current project has unsaved changes. Save it before closing or switching projects?",
      });

      if (decision === "cancel") {
        return false;
      }

      shouldSave = decision === "save";
    }

    startProjectCloseModal(reason, hasUnsavedChanges);

    try {
      if (hasUnsavedChanges) {
        if (shouldSave) {
          updateProjectCloseStep("save-project", "running", "Saving the latest .cffx project snapshot.");

          const saveOptions = getSaveOptions();
          if (!saveOptions) {
            updateProjectCloseStep("save-project", "failed", "The current project could not be serialized for save.");
            setProjectCloseModal((current) => ({
              ...current,
              error: "Project close stopped because the current project could not be prepared for saving.",
            }));
            return false;
          }

          const saveResult = await projectManager.saveProject(
            saveOptions,
            projectManager.projectPath() || undefined,
          );

          if (!saveResult.success) {
            const saveError = saveResult.error || "Project save failed.";
            updateProjectCloseStep("save-project", "failed", saveError);
            setProjectCloseModal((current) => ({
              ...current,
              error: saveError === "Save cancelled"
                ? "Project close was cancelled because the save dialog was cancelled."
                : saveError,
            }));
            return false;
          }

          updateProjectCloseStep("save-project", "completed", `Saved to ${getBasename(saveResult.path || projectManager.projectPath() || "project.cffx")}.`);
        } else {
          updateProjectCloseStep("save-project", "skipped", "Unsaved .cffx changes were discarded before closing the project.");
        }
      }

      const closeResult = await projectManager.clearProject({
        onProgress: ({ step, status, detail }) => {
          updateProjectCloseStep(step, status, detail);
        },
      });

      if (!closeResult.success) {
        setProjectCloseModal((current) => ({
          ...current,
          error: closeResult.error || "Project close failed.",
        }));
        return false;
      }

      // The project manager owns persistence. Release the workspace only once
      // closing succeeds so a failed or cancelled close leaves work intact.
      releaseWorkspace();

      if (closeResult.flushTimedOut) {
        toast.warning(
          "Project Closed With Pending Writes",
          "Background project DB writes were still finishing when the project close completed.",
        );
      } else if (reason === "close-project") {
        toast.success("Project Closed");
      }

      finishProjectCloseModal();
      if (reason === "close-project" && isFullEdition()) {
        setShowWelcomeModal(true);
      }
      return true;
    } catch (err) {
      const errorMsg = err instanceof Error ? err.message : String(err);
      setProjectCloseModal((current) => ({
        ...current,
        error: errorMsg,
      }));
      return false;
    }
  };
}
