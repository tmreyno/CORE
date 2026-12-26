import { describe, expect, it, vi } from "vitest";
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { CenterPaneComponent } from "./CenterPaneComponent";
import type { CenterTab } from "./types";

function renderComponent(component: () => any) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const dispose = render(component, container);
  return { container, dispose };
}

describe("CenterPaneComponent", () => {
  it("keeps a finding selectable when its own evidence container tab is missing or closed", () => {
    const evidence = (name: string): CenterTab => ({
      id: name, type: "evidence", title: name,
      file: { path: `/case/${name}`, filename: name, size: 123, container_type: "ad1" },
    });
    const finding: CenterTab = {
      id: "entry-542", type: "entry", title: "exact-64k.bin", subtitle: "lean.ad1",
      entry: {
        containerPath: "/case/lean.ad1", entryPath: "docs/exact-64k.bin",
        name: "exact-64k.bin", size: 65536, itemAddr: 542, isDir: false,
      },
    };
    const [tabs, setTabs] = createSignal<CenterTab[]>([
      evidence("text-and-pictures.ad1"), finding,
      { id: "pdf", type: "document", title: "Example.pdf" },
    ]);
    const [active, setActive] = createSignal(finding.id);
    const close = vi.fn();
    const { container, dispose } = renderComponent(() => (
      <CenterPaneComponent
        tabs={tabs} activeTabId={active} onTabSelect={setActive} onTabClose={close}
        onTabsChange={setTabs} viewMode={() => "document"} onViewModeChange={vi.fn()}
      ><div /></CenterPaneComponent>
    ));
    const entryTabs = () => Array.from(container.querySelectorAll<HTMLElement>('[role="tab"]'))
      .filter(tab => tab.textContent?.includes(finding.title));
    try {
      expect(container.querySelector('[title="3 open tabs"]')).toBeTruthy();
      expect(entryTabs()).toHaveLength(1);
      expect(entryTabs()[0].getAttribute("aria-selected")).toBe("true");
      setActive("pdf");
      entryTabs()[0].click();
      expect(active()).toBe(finding.id);
      setTabs(prev => [...prev, evidence("lean.ad1")]);
      expect(entryTabs()).toHaveLength(1);
      expect(container.querySelector('[title="Back to container info"]')).toBeTruthy();
      setTabs([finding]);
      expect(container.querySelector('[title="Back to container info"]')).toBeNull();
      expect(entryTabs()).toHaveLength(1);
      expect(entryTabs()[0].getAttribute("aria-selected")).toBe("true");
      entryTabs()[0].querySelector<HTMLButtonElement>('[aria-label="Close exact-64k.bin"]')!.click();
      expect(close).toHaveBeenCalledWith(finding.id);
    } finally {
      dispose();
      container.remove();
    }
  });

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
