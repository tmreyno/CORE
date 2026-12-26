import { createRoot, createSignal } from "solid-js";
import { expect, it, vi } from "vitest";
import { mockInvoke } from "../../../__tests__/setup";
import { useEvidenceTree } from "./useEvidenceTree";
import type { TreeExpansionState } from "../types";
vi.mock("../../../utils/platform", () => ({ isTauri: true }));
it("reloads AD1 folders when state arrives after mount and emits the first user change", async () => {
  const path = "/lab/file.ad1";
  const [state, setState] = createSignal<TreeExpansionState>();
  const emit = vi.fn((s: TreeExpansionState) => setState(s));
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(async (cmd) =>
    cmd === "container_get_root_children_v2"
      ? [{ name: "Docs", path: "Docs", is_dir: true, item_addr: 25 }]
      : [],
  );
  const { tree, dispose } = createRoot((dispose) => ({
    dispose,
    tree: useEvidenceTree({
      discoveredFiles: () => [
        { path, filename: "file.ad1", container_type: "ad1", size: 12 },
      ],
      typeFilter: () => null,
      onSelectEntry: vi.fn(),
      get initialExpansionState() {
        return state();
      },
      onExpansionStateChange: emit,
    }),
  }));
  try {
    setState({
      containers: [path],
      vfs: [],
      lazy: [],
      archive: [],
      ad1: [path + "::addr:25", path + "::addr:999"],
      selectedKey: "Docs",
    });
    await vi.waitFor(() =>
      expect(mockInvoke).toHaveBeenCalledWith(
        "container_get_children_at_addr_v2",
        expect.objectContaining({ addr: 25 }),
      ),
    );
    expect(mockInvoke).not.toHaveBeenCalledWith(
      "container_get_children_at_addr_v2",
      expect.objectContaining({ addr: 999 }),
    );
    expect(tree.isContainerExpanded(path)).toBe(true);
    tree.setSelectedEntryKey("new");
    expect(state()?.selectedKey).toBe("new");
    expect(emit).toHaveBeenCalledOnce();
  } finally {
    dispose();
  }
});
