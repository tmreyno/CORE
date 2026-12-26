import { expect, it } from "vitest";
import { render } from "solid-js/web";
import { ContainerHeader } from "../ContainerHeader";

it.each([
  ["Dataset Disk 01.ad1", " 01.ad1"],
  ["Dataset Disk 02.ad1", " 02.ad1"],
  ["Case-013.E01","-013.E01"],
  ["pc.E01",".E01"],
  ["Untitled",""],
])("preserves the full name and protects the suffix of %s", (name, end) => {
  const root = document.createElement("div");
  const dispose = render(() => <ContainerHeader name={name} path={"/evidence/" + name}
    isActive={false} isExpanded={false} isLoading={false} containerType="ad1"
    onClick={() => {}} onToggleSelection={() => {}} />, root);
  try {
    const label = root.querySelector('[title="' + name + '"]');
    expect(label?.textContent).toBe(name);
    expect(label?.lastElementChild?.textContent).toBe(end);
    expect(root.querySelector("input")?.getAttribute("aria-label")).toBe("Select " + name);
  } finally {
    dispose();
  }
});
