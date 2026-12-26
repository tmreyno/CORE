import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { CoverageDashboard, type CoverageProps } from "@/features/projects/components/project-dashboard/CoverageDashboard";
import {
  createIntegrityReview,
  IntegrityContext,
  type SegmentInventory,
  type EmbeddedResult,
} from "../integrity";
import type { IntegrityActions } from "./IntegrityWorkspace";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const files = ["disk.ad1", "media.E01"].map((filename) => ({
  path: filename,
  filename,
  container_type: filename.split(".")[1],
  size: 64,
}));
const inventory: SegmentInventory = {
  expected: 2,
  available: 2,
  issues: [],
  fingerprint: "set1",
  parts: [
    { number: 1, path: "disk.ad1", size: 32, issue: null },
    { number: 2, path: "disk.ad2", size: 32, issue: null },
  ],
};
const missing = {
  ...inventory,
  available: 1,
  issues: ["Missing segment"],
  parts: [inventory.parts[0], { number: 2, path: "disk.ad2", size: null, issue: "Absent" }],
};
const damage = {
  path: "items/DBMS.pdf",
  reason: "deflate error",
  segment: 2,
  logicalOffset: 900,
  physicalOffset: 1024,
  fileOffset: 300,
  itemAddr: 44,
  dataAddr: 55,
  size: 1400,
};
const result: EmbeddedResult = {
  matched: 4,
  unreadable: 2,
  mismatched: 0,
  noDigest: 0,
  md5Checked: 4,
  sha1Checked: 4,
  examples: [],
  readErrors: [],
  failures: [damage, { ...damage, path: "two.xml", itemAddr: 88, physicalOffset: 2200 }],
};
const native = vi.mocked(invoke);
let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  native.mockReset();
});
function setup() {
  const deps = {
    files: () => files,
    changed: vi.fn(),
    audit: vi.fn(),
    invalidate: vi.fn(),
    blocked: () => false,
  };
  const review = createIntegrityReview(deps);
  return { review, deps };
}
function mount() {
  const { review, deps } = setup();
  let parts = inventory;
  native.mockImplementation(async (cmd) => {
    if (cmd === "evidence_segment_inventory") return parts;
    if (cmd === "ad1_verify_embedded") return result;
    if (cmd === "logical_info_fast")
      return { e01: { stored_hashes: [{ algorithm: "SHA1", hash: "e".repeat(40) }] } };
    throw new Error(cmd);
  });
  const actions: IntegrityActions = {
    review,
    algorithm: () => "SHA-256",
    progress: () => undefined,
    checkPaths: vi.fn(async () => {}),
    compute: vi.fn(async (_file, _algorithm, guard) => {
      await guard();
      return "e".repeat(40);
    }),
    bookmark: vi.fn(),
    openEntry: vi.fn(),
  };
  const [offline, setOffline] = createSignal<string[]>([]);
  const props = {
    files,
    reviews: [],
    hashes: new Map(),
    errors: new Map(),
    inspect: vi.fn(),
    open: vi.fn(),
    integrity: actions,
    index: {
      opening: () => false,
      indexReady: () => true,
      indexing: () => false,
      indexError: () => undefined,
      stats: () => ({
        contentRequested: true,
        bySource: { "disk.ad1": { files: 6, searchable: 4, counts: { unreadable: 1 } } },
      }),
    },
  } as unknown as CoverageProps;
  const host = document.body.appendChild(document.createElement("div"));
  const unmount = render(
    () => (
      <IntegrityContext.Provider value={review}>
        <CoverageDashboard {...props} offline={offline()} />
      </IntegrityContext.Provider>
    ),
    host,
  );
  dispose = () => {
    unmount();
    host.remove();
  };
  const find = (name: string) =>
    [...host.querySelectorAll("button")].find(
      (b) => b.textContent?.trim() === name || b.getAttribute("aria-label") === name,
    );
  function click(name: string) {
    const b = find(name);
    expect(b, name).toBeDefined();
    expect(b!.disabled, name).toBe(false);
    b!.click();
  }
  click("Evidence integrity");
  return {
    review,
    deps,
    actions,
    host,
    find,
    click,
    inspect: props.inspect,
    setOffline,
    setParts: (p: SegmentInventory) => {
      parts = p;
    },
  };
}
it("shares a check across views, bookmarks exact locations, and restores only historical diagnostics", async () => {
  const { review, host, actions, inspect, find, click, setOffline } = mount();
  await vi.waitFor(() => expect(host.textContent).toContain("2 / 2 present"));
  expect(native.mock.calls.every(([cmd]) => cmd === "evidence_segment_inventory")).toBe(true);
  click("Needs attention · 1");
  expect(find("Review integrity of media.E01")).toBeUndefined();
  click("Review integrity of disk.ad1");
  const role = host.querySelectorAll("select")[1];
  role.value = "Working copy";
  role.dispatchEvent(new Event("change", { bubbles: true }));
  click("Verify embedded files");
  await vi.waitFor(() => expect(host.textContent).toContain("Unreadable files — 2"));
  click("Inspect index failures");
  expect(inspect).toHaveBeenCalledWith("disk.ad1", "unreadable");
  const filter = host.querySelector<HTMLInputElement>('[aria-label="Filter unreadable files"]')!;
  filter.value = "1024";
  filter.dispatchEvent(new Event("input", { bubbles: true }));
  expect(host.textContent).toContain("1 of 2 listed");
  click("Inspect file");
  expect(actions.openEntry).toHaveBeenCalledWith(
    expect.objectContaining({ itemAddr: 44, containerPath: "disk.ad1", entryPath: damage.path }),
  );
  click("Bookmark issue");
  expect(actions.bookmark).toHaveBeenCalledWith(
    expect.anything(),
    expect.stringContaining("part 2 at byte 1024"),
    expect.any(String),
  );
  setOffline(["disk.ad1"]);
  expect(find("Inspect file")).toBeUndefined();
  setOffline([]);
  click("Search coverage");
  click("Evidence integrity");
  await vi.waitFor(() => expect(review.refreshing()).toBe(false));
  click("Review integrity of disk.ad1");
  expect(find("Recheck embedded files")).toBeDefined();
  const snapshot = JSON.parse(JSON.stringify(review.snapshot()));
  expect(snapshot.sources[0].role).toBe("Working copy");
  expect(snapshot.sources[0].check.result.failures[0].itemAddr).toBe(0);
  review.restore(snapshot);
  review.navigate(true, "disk.ad1", damage.path);
  expect(host.textContent).toContain("Saved result from an earlier session");
  expect(host.textContent).toContain("1 of 2 listed");
  expect(find("Inspect file")).toBeUndefined();
  expect(find("Bookmark issue")).toBeUndefined();
});
it("uses the image algorithm and stops verification when a refresh identifies damage", async () => {
  const { click, review, actions, find, setParts, host } = mount();
  await vi.waitFor(() => expect(review.refreshing()).toBe(false));
  click("Review integrity of media.E01");
  const selector = () => host.querySelector<HTMLSelectElement>('[aria-label="Image under review"]')!;
  expect(selector().value).toBe("media.E01");
  selector().value = "disk.ad1";
  selector().dispatchEvent(new Event("change", { bubbles: true }));
  expect(review.selected()).toBe("disk.ad1");
  expect(selector().value).toBe("disk.ad1");
  review.navigate(true, "media.E01");
  expect(selector().value).toBe("media.E01");
  await vi.waitFor(() => expect(find("Verify SHA-1")?.disabled).toBe(false));
  click("Verify SHA-1");
  await vi.waitFor(() =>
    expect(actions.compute).toHaveBeenCalledWith(files[1], "SHA-1", expect.any(Function)),
  );
  expect(actions.algorithm()).toBe("SHA-256");
  setParts(missing);
  click("Refresh segments");
  await vi.waitFor(() => expect(host.textContent).toContain("Missing segment"));
  expect(actions.checkPaths).toHaveBeenCalledOnce();
  expect(host.querySelector<HTMLButtonElement>('[aria-label="Acquisition check"] button')?.disabled).toBe(
    true,
  );
  await review.verify("disk.ad1");
  expect(native.mock.calls.some(([cmd]) => cmd === "ad1_verify_embedded")).toBe(false);
});
it("rejects a swapped segment before a digest can be published and before trusting embedded results", async () => {
  const { review, deps } = setup();
  const other = { ...inventory, fingerprint: "replacement" };
  native.mockResolvedValueOnce(inventory).mockResolvedValueOnce(other);
  const publish = vi.fn();
  await review.verifyHash("disk.ad1", async (guard) => {
    await guard();
    publish();
    return "digest";
  });
  expect(publish).not.toHaveBeenCalled();
  expect(deps.invalidate).toHaveBeenCalledWith("disk.ad1");
  expect(review.get("disk.ad1").hashError).toContain("changed during hashing");
  native.mockResolvedValueOnce(other).mockResolvedValueOnce(result).mockResolvedValueOnce(inventory);
  await review.verify("disk.ad1");
  expect(review.get("disk.ad1").check?.error).toContain("changed");
  expect(review.get("disk.ad1").check?.result).toBeUndefined();
});
it("discards late completions even when the same source appears in another project", async () => {
  const { review, deps } = setup();
  let finish!: (r: EmbeddedResult) => void;
  native.mockResolvedValueOnce(inventory).mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  const job = review.verify("disk.ad1");
  await vi.waitFor(() => expect(native).toHaveBeenCalledWith("ad1_verify_embedded", { path: "disk.ad1" }));
  review.restore();
  finish(result);
  await job;
  expect(review.running()).toBeUndefined();
  expect(review.snapshot()).toBeUndefined();
  expect(deps.audit).not.toHaveBeenCalled();
});
