import { describe, expect, it, vi, beforeEach } from "vitest";
import { render } from "solid-js/web";
import { mockInvoke } from "../../__tests__/setup";
import { verificationState } from "./CoverageDashboard";
import { ProjectDashboard } from "./ProjectDashboardComponent";

vi.mock("../../utils/platform", () => ({
  isTauri: false,
}));

function renderComponent(component: () => any) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const dispose = render(component, container);
  return { container, dispose };
}

describe("ProjectDashboard", () => {
  beforeEach(() => {
    document.body.innerHTML = "";
  });

  it("wires empty-state project actions without loading native DB stats in browser preview", async () => {
    const onOpenProject = vi.fn();
    const onNewProject = vi.fn();
    const { container, dispose } = renderComponent(() => (
      <ProjectDashboard
        project={() => null}
        discoveredFiles={() => []}
        fileHashMap={() => new Map()}
        bookmarkCount={() => 0}
        noteCount={() => 0}
        onOpenProject={onOpenProject}
        onNewProject={onNewProject}
      />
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
    await Promise.resolve();
    expect(mockInvoke).not.toHaveBeenCalledWith("project_db_get_stats");
    dispose();
  });
});

it("counts only current evidence and links directly to notes", () => {
  const onOpenNotes = vi.fn();
  const hash = { algorithm: "SHA-256", hash: "abc", verified: true };
  const { container, dispose } = renderComponent(() => (
    <ProjectDashboard
      project={() => ({ name: "Example" } as import("../../types/project").FFXProject)}
      discoveredFiles={() => [{ path: "/image", filename: "image", size: 100, container_type: "ad1" }]}
      fileHashMap={() => new Map([["/image", hash], ["/nested", hash]])}
      bookmarkCount={() => 0} noteCount={() => 1} onOpenNotes={onOpenNotes}
    />
  ));
  expect(container.textContent).toContain("1 of 1 hashed");
  expect(container.textContent).toContain("1 verified");
  Array.from(container.querySelectorAll("button")).find(b => b.textContent?.includes("Notes"))!.click();
  expect(onOpenNotes).toHaveBeenCalledOnce();
  dispose();
});

it("separates cached and unreadable images, and opens the exact affected container", () => {
  const onReview = vi.fn();
  const onSearch = vi.fn();
  const files = ["a", "b"].map(dir => ({ path: "/" + dir + "/disk.ad1", filename: "disk.ad1", size: 120, container_type: "AD1" }));
  const hash = { algorithm: "MD5", hash: "a".repeat(32), verified: true };
  const { container, dispose } = renderComponent(() => (
    <ProjectDashboard project={() => ({name:"Case"} as import("../../types/project").FFXProject)}
      discoveredFiles={() => files} fileHashMap={() => new Map([
        [files[0].path, { ...hash, fromProjectCache: true }], [files[1].path, hash],
      ] as [string, import("../../types/hash").FileHashInfo][])}
      verificationErrors={() => new Map([[files[1].path, {error:"Damaged block"}]])}
      bookmarkCount={() => 0} noteCount={() => 0} onReview={onReview} onSearch={onSearch}
      indexStatus={() => "Limited coverage"} />
  ));
  try {
    expect(container.textContent).toContain("0 of 2 hashed");
    expect(container.textContent).toContain("0 verified");
    expect(container.textContent).toContain("1 saved hash needs rechecking.");
    const buttons = Array.from(container.querySelectorAll("button"));
    buttons.find(b => b.textContent?.includes("Damaged block"))!.click();
    expect(onReview).toHaveBeenCalledWith(files[1]);
    buttons.find(b => b.textContent?.includes("Limited coverage"))!.click();
    expect(onSearch).toHaveBeenCalledOnce();
  } finally { dispose(); }
});

it("distinguishes a matching prior calculation from stored evidence verification", () => {
  const digest = "a".repeat(64);
  const history = {
    algorithm: "SHA256", hash: digest, verifiedAgainst: digest, comparisonSource: "history" as const,
  };
  expect(verificationState({ ...history, verifiedAgainst: undefined })).toBe("No comparison");
  expect(verificationState({ ...history, verifiedAgainst: "b".repeat(64) })).toBe("Hash mismatch");
  expect(verificationState({ ...history, verified: null })).toBe("Prior calculation matches");
  expect(verificationState({ ...history, verified: true })).toBe("Prior calculation matches");
  expect(verificationState({ ...history, verified: true, comparisonSource: "stored" })).toBe("Verified");
  expect(verificationState({ ...history, fromProjectCache: true })).toBe("Recheck saved hash");
  expect(verificationState(history, undefined, true)).toBe("Unavailable");
});
