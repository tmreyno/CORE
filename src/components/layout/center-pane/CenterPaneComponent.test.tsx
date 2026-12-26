import { describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { CenterPaneComponent } from "./CenterPaneComponent";

function renderComponent(component: () => any) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const dispose = render(component, container);
  return { container, dispose };
}

describe("CenterPaneComponent", () => {
  it("wires no-project New Project and Open Project actions", () => {
    const onNewProject = vi.fn();
    const onOpenProject = vi.fn();
    const { container, dispose } = renderComponent(() => (
      <CenterPaneComponent
        tabs={() => []}
        activeTabId={() => null}
        onTabSelect={vi.fn()}
        onTabClose={vi.fn()}
        onTabsChange={vi.fn()}
        viewMode={() => "info"}
        onViewModeChange={vi.fn()}
        onNewProject={onNewProject}
        onOpenProject={onOpenProject}
      >
        <div />
      </CenterPaneComponent>
    ));

    const buttons = Array.from(container.querySelectorAll("button"));
    const newProjectButton = buttons.find((button) =>
      button.textContent?.includes("New Project"),
    );
    const openProjectButton = buttons.find((button) =>
      button.textContent?.includes("Open Project"),
    );

    expect(newProjectButton).toBeDefined();
    expect(openProjectButton).toBeDefined();

    newProjectButton!.click();
    openProjectButton!.click();

    expect(onNewProject).toHaveBeenCalledTimes(1);
    expect(onOpenProject).toHaveBeenCalledTimes(1);
    dispose();
  });
});

describe("Project workspace", () => {
  const files = Array.from({ length: 7 }, (_, i) => ({
    path: `/case/Device${i}/image.ad1`, filename: "image.ad1", size: 1024, container_type: "ad1",
  }));

  it("filters across all files and opens the matching path even with duplicate names", () => {
    const onSelect = vi.fn();
    const onSaved = vi.fn();
    const onSearch = vi.fn();
    const onReport = vi.fn();
    const { container, dispose } = renderComponent(() => (
      <CenterPaneComponent
        tabs={() => []} activeTabId={() => null} onTabSelect={vi.fn()} onTabClose={vi.fn()}
        onTabsChange={vi.fn()} viewMode={() => "info"} onViewModeChange={vi.fn()}
        projectName={() => "Example"} evidenceCount={() => files.length}
        projectActions={{
          files: () => files, busy: () => false, scanDir: () => "/case",
          onSelect, onBrowse: vi.fn(), onSaved, onSearch, onReport,
        }}
      ><div /></CenterPaneComponent>
    ));
    expect(container.textContent).toContain("Showing 5 of 7");
    expect(container.textContent).not.toContain("Activity timeline");
    const input = container.querySelector("input")!;
    input.value = "device6";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    container.querySelector<HTMLButtonElement>("button[title]")!.click();
    expect(onSelect).toHaveBeenCalledWith(files[6]);
    Array.from(container.querySelectorAll("button")).find(b => b.textContent?.includes("Bookmarks"))!.click();
    expect(onSaved).toHaveBeenCalledOnce();
    const buttons = Array.from(container.querySelectorAll("button"));
    buttons.find(b => b.textContent?.includes("Search evidence"))!.click();
    buttons.find(b => b.textContent?.includes("New report"))!.click();
    expect(onSearch).toHaveBeenCalledOnce();
    expect(onReport).toHaveBeenCalledOnce();
    dispose();
  });
});
