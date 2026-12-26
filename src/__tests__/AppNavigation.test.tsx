import { render } from "solid-js/web";
import { it, expect, vi } from "vitest";
import { AppRouter } from "../AppRouter";

it("connects first launch, case creation, navigation and the guide", async () => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  vi.stubGlobal("matchMedia", () => ({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  }));
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(() => <AppRouter />, host);
  try {
    const button = (label: string) =>
      Array.from(document.querySelectorAll("button")).find(
        (el) => el.textContent?.trim() === label,
      );
    await vi.waitFor(() => expect(button("New Project")).toBeDefined());
    button("New Project")!.click();
    await vi.waitFor(() => expect(button("Reports")?.disabled).toBe(false));
    const layoutButton = (name: string) =>
      Array.from(host.querySelectorAll<HTMLButtonElement>('nav[aria-label="Investigation layouts"] button'))
        .find(b => b.textContent?.trim() === name)!;
    for (const name of ["Browse", "Examine", "Findings", "Report", "Browse"]) {
      layoutButton(name).click();
      expect(layoutButton(name).getAttribute("aria-pressed")).toBe("true");
      if (name === "Examine") {
        layoutButton("Save layout").click();
        layoutButton("Reset").click();
      }
      if (name === "Report") {
        await vi.waitFor(() => expect(host.textContent).toContain("No reports yet"));
      } else {
        expect(host.textContent).not.toContain("No reports yet");
      }
    }
    for (const name of [
      "Project",
      "Evidence",
      "Activity",
      "Findings",
      "Reports",
      "Help",
    ]) {
      const destination = Array.from(
        host.querySelectorAll<HTMLButtonElement>("nav button"),
      ).find((el) => el.textContent?.trim() === name)!;
      expect(destination.disabled).toBe(false);
      destination.click();
      if (name === "Project") {
        await vi.waitFor(() => expect(button("0 active jobs")).toBeDefined());
        expect(host.textContent).toContain("Resume investigation");
        button("0 active jobs")!.click();
        expect(button("Running")?.getAttribute("aria-pressed")).toBe("true");
        expect(host.textContent).toContain("No running jobs");
        destination.click();
        await vi.waitFor(() => expect(button("0 job issues")).toBeDefined());
        button("0 job issues")!.click();
        expect(button("Errors")?.getAttribute("aria-pressed")).toBe("true");
        expect(host.textContent).toContain("No current job errors");
        button("Review project health")!.click();
        await vi.waitFor(() => expect(host.textContent).toContain("Project health"));
      }
      if (name === "Reports") {
        await vi.waitFor(() =>
          expect(host.textContent).toContain("No reports yet"),
        );
        expect(host.textContent).not.toContain("TypeError");
      }
      if (name === "Activity") {
        for (const view of ["Running", "Errors", "History", "Timeline"]) {
          button(view)!.click();
          expect(button(view)?.getAttribute("aria-pressed")).toBe("true");
        }
      }
    }
    await vi.waitFor(() =>
      expect(host.textContent).toContain("Getting Started"),
    );
  } finally {
    dispose();
    host.remove();
    vi.unstubAllGlobals();
  }
});
