// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createSignal } from "solid-js";
import {
  type ProjectCloseModalStep, type ProjectCloseModalStepStatus,
} from "@/features/projects/components/project/ProjectCloseModal";

export type CloseWorkflowReason = "close-project" | "switch-project" | "new-project" | "window-close";
type ProjectCloseUiStepId =
  | "save-project"
  | "end-session"
  | "flush-db-sync"
  | "checkpoint-db"
  | "close-db"
  | "clear-state";

interface ProjectCloseModalState {
  show: boolean;
  title: string;
  message: string;
  error: string | null;
  steps: ProjectCloseModalStep[];
}

export function useProjectCloseModal() {
  const buildProjectCloseSteps = (includeSaveStep: boolean): ProjectCloseModalStep[] => {
    const steps: ProjectCloseModalStep[] = [];

    if (includeSaveStep) {
      steps.push({
        id: "save-project",
        label: "Save project file",
        detail: "Writing the latest .cffx project snapshot to disk.",
        status: "pending",
      });
    }

    return steps.concat([
      {
        id: "end-session",
        label: "Finalize session",
        detail: "Closing the active session and capturing the final activity state.",
        status: "pending",
      },
      {
        id: "flush-db-sync",
        label: "Drain database writes",
        detail: "Waiting for queued .ffxdb writes to finish.",
        status: "pending",
      },
      {
        id: "checkpoint-db",
        label: "Checkpoint project database",
        detail: "Folding WAL data back into the main .ffxdb file.",
        status: "pending",
      },
      {
        id: "close-db",
        label: "Close project database",
        detail: "Closing the project database connection for this window.",
        status: "pending",
      },
      {
        id: "clear-state",
        label: "Clear project state",
        detail: "Resetting project-specific UI and in-memory state.",
        status: "pending",
      },
    ]);
  };

  const [projectCloseModal, setProjectCloseModal] = createSignal<ProjectCloseModalState>({
    show: false,
    title: "",
    message: "",
    error: null,
    steps: [],
  });

  const updateProjectCloseStep = (
    id: ProjectCloseUiStepId,
    status: ProjectCloseModalStepStatus,
    detail?: string,
  ) => {
    setProjectCloseModal((current) => ({
      ...current,
      steps: current.steps.map((step) =>
        step.id === id
          ? {
              ...step,
              status,
              detail: detail ?? step.detail,
            }
          : step,
      ),
    }));
  };

  const startProjectCloseModal = (
    reason: CloseWorkflowReason,
    includeSaveStep: boolean,
  ) => {
    const title = reason === "window-close"
      ? "Saving Before Close"
      : reason === "switch-project"
        ? "Closing Current Project"
        : reason === "new-project"
          ? "Preparing New Project"
          : "Closing Project";

    const message = reason === "window-close"
      ? "Finalizing project state before the window closes."
      : reason === "switch-project"
        ? "Saving and closing the current project before loading the selected project."
        : reason === "new-project"
          ? "Saving and closing the current project before creating the new project."
          : "Saving and closing the current project. The steps below reflect exactly what is being finalized.";

    setProjectCloseModal({
      show: true,
      title,
      message,
      error: null,
      steps: buildProjectCloseSteps(includeSaveStep),
    });
  };

  const finishProjectCloseModal = () => {
    setProjectCloseModal({
      show: false,
      title: "",
      message: "",
      error: null,
      steps: [],
    });
  };

  return {
    startProjectCloseModal, updateProjectCloseStep, setProjectCloseModal,
    finishProjectCloseModal, projectCloseModal,
  };
}

export type ProjectCloseModal = ReturnType<typeof useProjectCloseModal>;
