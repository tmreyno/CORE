// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/** Browser-preview import and compatibility defaults for older .cffx files. */
import { generateId, PROJECT_FILE_VERSION, type FFXProject } from "../../types/project";

type BrowserProjectFile = {
  path: string;
  project: FFXProject;
};

let activeBrowserProjectPickerCancel: (() => void) | null = null;
const BROWSER_PROJECT_PICKER_CANCEL_GRACE_MS = 1_500;

export function parseBrowserProjectFile(content: string, fallbackPath: string): BrowserProjectFile {
  const parsed = JSON.parse(content) as Partial<FFXProject>;

  if (!parsed || typeof parsed !== "object" || !parsed.name || !parsed.root_path) {
    throw new Error("Selected file is not a valid CORE-FFX project");
  }

  return {
    path: fallbackPath,
    project: {
      ...(parsed as FFXProject),
      version: typeof parsed.version === "number" ? parsed.version : PROJECT_FILE_VERSION,
      project_id: parsed.project_id || generateId(),
      tabs: parsed.tabs || [],
      users: parsed.users || [],
      sessions: parsed.sessions || [],
      activity_log: parsed.activity_log || [],
      bookmarks: parsed.bookmarks || [],
      notes: parsed.notes || [],
      tags: parsed.tags || [],
      reports: parsed.reports || [],
      saved_searches: parsed.saved_searches || [],
      recent_directories: parsed.recent_directories || [],
      open_directories: parsed.open_directories || [],
    },
  };
}

export function pickBrowserProjectFile(): Promise<BrowserProjectFile | null> {
  if (typeof document === "undefined") {
    return Promise.resolve(null);
  }

  activeBrowserProjectPickerCancel?.();

  return new Promise((resolve, reject) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".cffx,application/json";
    input.style.display = "none";
    let settled = false;
    let focusCheck: number | undefined;

    const cleanup = () => {
      window.removeEventListener("focus", handleWindowFocus);
      if (focusCheck !== undefined) {
        window.clearTimeout(focusCheck);
      }
      if (activeBrowserProjectPickerCancel === cancelCurrent) {
        activeBrowserProjectPickerCancel = null;
      }
      input.remove();
    };

    const finish = (selected: BrowserProjectFile | null) => {
      if (settled) return;
      settled = true;
      cleanup();
      resolve(selected);
    };

    const fail = (err: unknown) => {
      if (settled) return;
      settled = true;
      cleanup();
      reject(err);
    };

    const cancelCurrent = () => {
      finish(null);
    };

    function handleWindowFocus() {
      if (focusCheck !== undefined) {
        window.clearTimeout(focusCheck);
      }

      focusCheck = window.setTimeout(() => {
        if (!input.files?.length) {
          finish(null);
        }
      }, BROWSER_PROJECT_PICKER_CANCEL_GRACE_MS);
    }

    activeBrowserProjectPickerCancel = cancelCurrent;

    input.addEventListener("cancel", () => {
      finish(null);
    }, { once: true });

    input.addEventListener("change", async () => {
      try {
        const file = input.files?.[0];
        if (!file) {
          finish(null);
          return;
        }

        const content = await file.text();
        const fallbackPath = file.name.endsWith(".cffx") ? file.name : `${file.name}.cffx`;
        finish(parseBrowserProjectFile(content, fallbackPath));
      } catch (err) {
        fail(err);
      }
    }, { once: true });

    window.addEventListener("focus", handleWindowFocus);
    document.body.appendChild(input);
    input.click();
  });
}
