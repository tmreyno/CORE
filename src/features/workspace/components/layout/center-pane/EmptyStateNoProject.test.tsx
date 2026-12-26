import { expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { EmptyStateNoProject } from "./EmptyStateNoProject";

vi.mock("@/utils/platform", () => ({ isTauri: true, isMac: true }));
vi.mock("@/features/projects/components/RecentProjectsList", () => ({ RecentProjectsList: () => null }));

it("opens only an absolute project path through the normal project handler", () => {
  const load = vi.fn();
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(() => <EmptyStateNoProject onOpenProject={load} />, root);
  try {
    const input = root.querySelector("input")!;
    const submit = (value: string) => {
      input.value = value;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      root.querySelector("form")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    };
    submit("case.cffx");
    submit("/evidence/disk.E01");
    expect(load).not.toHaveBeenCalled();
    submit(" /case review/project.cffx ");
    expect(load).toHaveBeenLastCalledWith("/case review/project.cffx");
    submit("C:\\cases\\demo.CFFX");
    expect(load).toHaveBeenLastCalledWith("C:\\cases\\demo.CFFX");
  } finally {
    dispose();
    root.remove();
  }
});
