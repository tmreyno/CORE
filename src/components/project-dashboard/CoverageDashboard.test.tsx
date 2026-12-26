import { expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { FileHashInfo } from "../../types/hash";
import {
  CoverageDashboard,
  verificationState,
  type CoverageProps,
} from "./CoverageDashboard";

it("shows the difference between a saved hash, a current match and an unverified digest", () => {
  const verified = { hash: "abc", verified: true } as FileHashInfo;
  expect(verificationState(verified)).toBe("Verified");
  expect(verificationState({ ...verified, fromProjectCache: true })).toBe(
    "Recheck saved hash",
  );
  expect(verificationState({ ...verified, verified: false })).toBe(
    "Hash mismatch",
  );
  expect(verificationState(verified, { error: "damaged" })).toBe(
    "Verification failed",
  );
  expect(verificationState(verified, undefined, true)).toBe("Unavailable");
  expect(verificationState({ hash: "abc" } as FileHashInfo)).toBe(
    "No comparison",
  );
});

it("counts review decisions per image and opens a source-scoped read failure search", () => {
  const root = document.body.appendChild(document.createElement("div"));
  const inspect = vi.fn();
  const sources = ["a.ad1", "b.E01"];
  const props = {
    files: sources.map((path) => ({ path, filename: path })),
    hashes: new Map(),
    errors: new Map(),
    offline: [],
    open: vi.fn(),
    inspect,
    reviews: ["Pending", "Reviewed"].map((status) => ({
      status,
      entry: { containerPath: "a.ad1" },
    })),
    index: {
      opening: () => false,
      indexReady: () => true,
      indexing: () => false,
      indexError: () => undefined,
      stats: () => ({
        contentRequested: true,
        bySource: {
          "a.ad1": { files: 8, searchable: 3, counts: { unreadable: 2 } },
          "b.E01": { files: 5, searchable: 4, counts: { extracted: 4 } },
        },
      }),
    },
  } as unknown as CoverageProps;
  const dispose = render(() => <CoverageDashboard {...props} />, root);
  try {
    const rows = root.querySelectorAll("article");
    expect(root.textContent).toContain("Index read failures");
    expect(rows[0].textContent).toContain("Check embedded file hashes");
    expect(rows[1].textContent).not.toContain("Check embedded file hashes");
    expect(rows[0].textContent).toContain("7 awaiting review");
    expect(rows[1].textContent).toContain("5 awaiting review");
    rows[0]
      .querySelector<HTMLButtonElement>('[title*="coverage:unreadable"]')!
      .click();
    expect(inspect).toHaveBeenCalledWith("a.ad1", "unreadable");
    const input = root.querySelector("input")!;
    input.value = "e01";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    expect(root.querySelectorAll("article")).toHaveLength(1);
    expect(root.querySelector("article")!.textContent).toContain("b.E01");
  } finally {
    dispose();
    root.remove();
  }
});
