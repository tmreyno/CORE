import { createRoot } from "solid-js";
import { expect, it, vi } from "vitest";
import { mockInvoke } from "@/__tests__/setup";
import { useCenterPaneTabs } from "@/features/workspace/hooks/useCenterPaneTabs";
import type { SelectedEntry } from "../../components/EvidenceTree";
import type { DiscoveredFile } from "@/types";

vi.mock("@/utils/platform", () => ({ isTauri: true }));
vi.mock("@/features/projects/state/projectHelpers", () => ({ createDocumentEntry: vi.fn() }));

const path = "/case/image.E01";
const file = { path, filename: "image.E01", container_type: "E01" } as DiscoveredFile;
const entry = { containerPath: path, entryPath: "/test.txt", name: "test.txt" } as SelectedEntry;

it("retains readers until the last image or child tab closes", () => {
  createRoot(dispose => {
    const tabs = useCenterPaneTabs();
    tabs.openEvidenceFile(file);
    tabs.openContainerEntry(entry);
    tabs.closeTab(tabs.tabs()[0].id);
    expect(mockInvoke).not.toHaveBeenCalled();
    tabs.closeTab(tabs.tabs()[0].id);
    expect(mockInvoke).toHaveBeenCalledExactlyOnceWith("vfs_close_container", { containerPath: path });
    dispose();
  });
});

it("releases each image once when closing all tabs", () => {
  createRoot(dispose => {
    const tabs = useCenterPaneTabs();
    tabs.openEvidenceFile(file);
    tabs.openContainerEntry(entry);
    tabs.openEvidenceFile({ ...file, path: "/case/other.E01" });
    tabs.closeAllTabs();
    expect(mockInvoke).toHaveBeenCalledTimes(2);
    expect(mockInvoke).toHaveBeenCalledWith("vfs_close_container", { containerPath: path });
    expect(mockInvoke).toHaveBeenCalledWith("vfs_close_container", { containerPath: "/case/other.E01" });
    dispose();
  });
});
