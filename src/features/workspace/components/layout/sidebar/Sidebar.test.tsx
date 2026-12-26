import { describe, it, expect, vi } from "vitest";
import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { Sidebar } from "./Sidebar";
import { WORKSPACE_PRESETS } from "@/features/settings/components/preferences";
import type { LeftPanelMode, LeftPanelTab } from "./types";
describe("main navigation", () => {
  for (const preset of WORKSPACE_PRESETS.filter((p) => !p.isCustom)) {
    it(preset.name, () => {
      const host = document.createElement("div");
      document.body.appendChild(host);
      const [tab, setTab] = createSignal<LeftPanelTab>("evidence");
      const [mode, setMode] = createSignal<LeftPanelMode>("tabs");
      const [project, setProject] = createSignal(false);
      const refreshDocs = vi.fn(),
        refreshDb = vi.fn(),
        dedup = vi.fn(),
        collect = vi.fn(),
        list = vi.fn(),
        reportType = vi.fn();
      const onHelp = vi.fn(),
        onSearch = vi.fn(),
        onReport = vi.fn();
      const dispose = render(
        () => (
          <Sidebar
            activeTab={tab}
            onTabChange={setTab}
            collectionMode={preset.id === "collection"}
            viewMode={mode}
            onViewModeChange={setMode}
            busy={() => false}
            hasEvidence={project}
            hasDiscoveredFiles={project}
            hasProject={project}
            isModuleEnabled={(m) => preset.modules.includes(m)}
            onRefreshCaseDocs={refreshDocs}
            onRefreshProcessed={refreshDb}
            onDeduplication={dedup}
            onEvidenceCollection={collect}
            onEvidenceCollectionList={list}
            onReportType={reportType}
            onHelp={onHelp}
            onCommandPalette={vi.fn()}
            onSettings={vi.fn()}
            onSearch={onSearch}
            onReport={onReport}
            onExport={vi.fn()}
            theme={() => "dark"}
            resolvedTheme={() => "dark"}
            cycleTheme={vi.fn()}
          />
        ),
        host,
      );
      try {
        const buttons = () =>
          Array.from(host.querySelectorAll<HTMLButtonElement>("nav button"));
        const get = (s: string) =>
          buttons().find((b) => b.textContent?.trim() === s);
        expect(get("Search")?.disabled).toBe(true);
        setProject(true);
        if (preset.id === "full") {
          for (const [button, name, handler] of [
            ["Databases", "Refresh Databases", refreshDb],
            ["Case documents", "Refresh Documents", refreshDocs],
            ["Search", "File Deduplication", dedup],
          ] as const) {
            get(button)!.dispatchEvent(
              new MouseEvent("contextmenu", {
                bubbles: true,
                cancelable: true,
              }),
            );
            const item = Array.from(
              document.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'),
            ).find((el) => el.textContent?.includes(name));
            expect(item?.disabled).toBe(false);
            item!.click();
            expect(handler).toHaveBeenCalledOnce();
          }
        }
        if (preset.id === "collection") {
          get("Collect")!.click();
          get("Collections")!.click();
          get("Custody")!.click();
          expect(collect).toHaveBeenCalledOnce();
          expect(list).toHaveBeenCalledOnce();
          expect(reportType).toHaveBeenCalledWith("chain_of_custody");
        }
        get("Search")!.click();
        expect(onSearch).toHaveBeenCalledOnce();
        get("View")!.click();
        expect(mode()).toBe("unified");
        for (const name of [
          "Project",
          "Evidence",
          "Search",
          "Findings",
          "Reports",
          "Activity",
        ])
          expect(get(name)).toBeDefined();
        get("Evidence")!.click();
        expect(mode()).toBe("unified");
        expect(get("Evidence")?.getAttribute("aria-current")).toBe("page");
        get("Help")!.click();
        expect(onHelp).toHaveBeenCalledOnce();
        if (get("Reports")) {
          get("Reports")!.click();
          expect(onReport).toHaveBeenCalledOnce();
        }
      } finally {
        dispose();
        host.remove();
      }
    });
  }
});
