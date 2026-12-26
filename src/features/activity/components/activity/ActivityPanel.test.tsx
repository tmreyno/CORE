import { describe, expect, it, beforeEach } from "vitest";
import { render } from "solid-js/web";
import { save } from "@tauri-apps/plugin-dialog";
import { ActivityPanel } from "./ActivityPanel";
import { createEmptyProject } from "@/types/project";
import { ToastProvider } from "@/shared/components/Toast";

function renderComponent(component: () => any) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const dispose = render(component, container);
  return { container, dispose };
}

function buttonByText(container: HTMLElement, text: string): HTMLButtonElement {
  const button = Array.from(container.querySelectorAll("button")).find((candidate) =>
    candidate.textContent?.includes(text),
  );
  expect(button).toBeDefined();
  return button as HTMLButtonElement;
}

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("ActivityPanel", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  it("preserves exact activity and session timestamps in tooltips", () => {
    const project = createEmptyProject("/cases/test", "examiner", "0.1.112", "test");
    const timestamp = "2025-11-02T01:30:00.0000001-09:00";
    const started_at = "2025-11-02T01:30:00.0000002-08:00";
    const ended_at = "2025-11-02T01:30:00.0000003-09:00";
    project.activity_log = [{
      id: "1", timestamp, user: "examiner", category: "file", action: "open", description: "Opened",
    }];
    project.sessions = [{
      session_id: "s1", user: "examiner", started_at, ended_at, app_version: "0.1.112",
    }];
    const { container, dispose } = renderComponent(() => (
      <ToastProvider><ActivityPanel project={project} /></ToastProvider>
    ));
    const titles = Array.from(container.querySelectorAll("span[title]"), el => el.getAttribute("title"));
    expect(titles).toEqual(expect.arrayContaining([timestamp, started_at, ended_at]));
    dispose();
  });

  it("shows a browser-preview message instead of opening a native activity export dialog", async () => {
    const project = createEmptyProject("/cases/1827-1001", "examiner", "0.1.112", "1827-1001");
    const { container, dispose } = renderComponent(() => (
      <ToastProvider>
        <ActivityPanel project={project} />
      </ToastProvider>
    ));

    buttonByText(container, "Export CSV").click();
    await tick();

    expect(save).not.toHaveBeenCalled();
    expect(document.body.textContent).toContain(
      "Activity export file saving is available in the desktop app.",
    );
    dispose();
  });

  it("shows a browser-preview message instead of opening a native timeline export dialog", async () => {
    const project = createEmptyProject("/cases/1827-1001", "examiner", "0.1.112", "1827-1001");
    const { container, dispose } = renderComponent(() => (
      <ToastProvider>
        <ActivityPanel project={project} />
      </ToastProvider>
    ));

    buttonByText(container, "Timeline JSON").click();
    await tick();

    expect(save).not.toHaveBeenCalled();
    expect(document.body.textContent).toContain(
      "Activity export file saving is available in the desktop app.",
    );
    dispose();
  });
});
