import { render } from "solid-js/web";
import { expect, it, vi } from "vitest";
import { SearchPanel } from "./SearchPanelComponent";
import { coverageDescription, EvidenceCoverage } from "./EvidenceCoverage";
import type { SearchPanelProps } from "./types";
import { save } from "@tauri-apps/plugin-dialog";
import { exportSearchResults } from "../../api/search";

vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn() }));
vi.mock("../../api/search", () => ({ exportSearchResults: vi.fn() }));

it("shows limited coverage on zero results and exports the bound evidence snapshot", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const index = {
    opening: () => false,
    indexReady: () => true,
    indexing: () => false,
    indexError: () => "",
    stats: () => ({
      contentIndexedDocs: 2,
      coverage: {
        status: "partial",
        counts: { extracted: 2, unreadable: 1, encrypted: 1 },
        limited: 2,
        inventoryRecorded: true,
      },
    }),
  } as unknown as SearchPanelProps["searchIndex"];
  const options = { query: "missing", matchMode: "wholeWord" as const };
  const run: SearchPanelProps["onSearch"] = async (
    _,
    _filters,
    _warn,
    page,
  ) => {
    page?.report({ totalHits: 0, count: 0, snapshot: "stamp", options });
    return [];
  };
  vi.mocked(save).mockResolvedValue("/case/results.jsonl");
  vi.mocked(exportSearchResults)
    .mockResolvedValueOnce({
      path: "/case/results.jsonl",
      sha256: "a".repeat(64),
      totalHits: 0,
    })
    .mockRejectedValueOnce(new Error("Index changed"));
  const dispose = render(
    () => (
      <SearchPanel
        isOpen
        onClose={vi.fn()}
        onSelectResult={vi.fn()}
        searchIndex={index}
        projectKey="case" sessionId="session"
        initialQuery="missing"
        onSearch={run}
      />
    ),
    host,
  );
  try {
    await vi.waitFor(
      () => expect(host.textContent).toContain("Search coverage was limited"),
      { timeout: 3000 },
    );
    expect(host.textContent).toContain("coverage:unreadable");
    expect(host.textContent).toContain("coverage:encrypted");
    const button = () =>
      Array.from(host.querySelectorAll("button")).find(
        (b) => b.textContent === "Export all evidence hits",
      )!;
    button().click();
    await vi.waitFor(() =>
      expect(host.textContent).toContain("SHA-256 " + "a".repeat(64)),
    );
    expect(exportSearchResults).toHaveBeenCalledWith(
      options,
      "stamp",
      "/case/results.jsonl",
      { projectId: "case", sessionId: "session" },
    );
    button().click();
    await vi.waitFor(() =>
      expect(host.textContent).toContain("Search export failed"),
    );
    expect(host.textContent).not.toContain("Saved 0");
  } finally {
    dispose();
    host.remove();
  }
});

it("separates a names-only pass from extraction and missing inventory", () => {
  const description = coverageDescription({
    status: "partial",
    total: 130_000,
    counts: { directory: 8_000, metadata_only: 121_407, empty: 593 },
    limited: 121_407,
    inventoryRecorded: true,
  });
  expect(description).toBe(
    `${(122_000).toLocaleString()} files · ${(8_000).toLocaleString()} folders · Names and paths only`,
  );
  const mixed = coverageDescription({
    status: "partial",
    counts: {
      directory: 1,
      metadata_only: 4,
      extracted: 3,
      partial: 2,
      unreadable: 1,
    },
    limited: 7,
    inventoryRecorded: false,
  });
  expect(mixed).toBe(
    "10 files · 1 folder · 4 names only · 2 with limited or unavailable text · 1 read failure · Inventory unconfirmed",
  );
  expect(coverageDescription({ status: "empty" })).toBe("No indexed entries");
  expect(coverageDescription({ status: "unavailable" })).toBe(
    "Coverage unavailable",
  );
});

it("can inspect coverage across the index and restore a scoped, filtered search", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const index = {
    opening: () => false,
    indexReady: () => true,
    indexing: () => false,
    indexError: () => "",
    stats: () => ({
      contentRequested: true,
      contentIndexedDocs: 0,
      coverage: {
        status: "partial",
        counts: { directory: 1, unsupported: 20, unreadable: 2 },
        limited: 22,
        inventoryRecorded: false,
        textLimitBytes: 128 * 1024,
        sourceLimitBytes: 8 * 1024 * 1024,
      },
    }),
  } as unknown as SearchPanelProps["searchIndex"];
  const filters = {
    source: "evidence" as const,
    containerPath: "/lab/drive.E01",
    matchMode: "regex" as const,
    fileTypes: [".txt"],
    contentOnly: true,
  };
  const run = vi.fn(async () => []);
  const dispose = render(
    () => (
      <SearchPanel
        isOpen
        sources={["/lab/drive.E01", "/lab/other.ad1"]}
        onClose={vi.fn()}
        onSelectResult={vi.fn()}
        searchIndex={index}
        resumeSearch={{ query: "note.*", filters, expanded: true, scroll: 0 }}
        onSearch={run}
      />
    ),
    host,
  );
  try {
    await vi.waitFor(() => expect(run).toHaveBeenCalledTimes(1));
    expect(host.textContent).toContain("No searchable text extracted");
    expect(host.textContent).toContain("Rebuild content index");
    expect(host.textContent).toContain("128 KiB");
    expect(host.textContent).toContain("2 MiB");
    expect(host.textContent).toContain("Verify embedded files");
    expect(host.textContent).toContain("8 MiB");
    expect(host.textContent).toContain("check that all image segments");
    const summary = host.querySelector("summary")!;
    summary.click();
    expect(
      host.querySelector<HTMLInputElement>("input[type=text]")?.value,
    ).toBe("note.*");
    expect(run).toHaveBeenCalledTimes(1);
    host
      .querySelector<HTMLButtonElement>('button[title$="coverage:directory"]')!
      .click();
    expect(host.querySelector("details")!.open).toBe(false);
    await vi.waitFor(() =>
      expect(run).toHaveBeenLastCalledWith(
        "coverage:directory",
        { source: "evidence", matchMode: "standard", includeDirs: true },
        expect.any(Function),
        expect.anything(),
      ),
    );
    summary.click();
    host
      .querySelector<HTMLButtonElement>('button[title$="coverage:unreadable"]')!
      .click();
    await vi.waitFor(() =>
      expect(run).toHaveBeenLastCalledWith(
        "coverage:unreadable",
        { source: "evidence", matchMode: "standard", includeDirs: false },
        expect.any(Function),
        expect.anything(),
      ),
    );
    Array.from(host.querySelectorAll("button"))
      .find((b) => b.textContent === "Restore search")!
      .click();
    await vi.waitFor(() =>
      expect(run).toHaveBeenLastCalledWith(
        "note.*",
        filters,
        expect.any(Function),
        expect.anything(),
      ),
    );
    expect(
      host
        .querySelector('[aria-label="Toggle filters"]')
        ?.getAttribute("aria-pressed"),
    ).toBe("true");
    expect(host.textContent).not.toContain("Restore search");
  } finally {
    dispose();
    host.remove();
  }
});

it("searches project records while evidence indexing is in progress", async () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const index = {
    opening: () => false,
    indexReady: () => true,
    indexing: () => true,
    paused: () => false,
    stopping: () => false,
    changing: () => false,
    indexProgress: () => null,
    controlError: () => "",
    indexError: () => "Evidence read error",
    stats: () => ({ coverage: { status: "partial" } }),
  } as unknown as SearchPanelProps["searchIndex"];
  const run = vi.fn(async () => []);
  const dispose = render(
    () => (
      <SearchPanel
        isOpen
        onClose={vi.fn()}
        onSelectResult={vi.fn()}
        searchIndex={index}
        initialQuery="notes"
        onSearch={run}
      />
    ),
    host,
  );
  try {
    expect(host.textContent).toContain("Updating search index");
    const scope = host.querySelector("select")!;
    scope.value = "records";
    scope.dispatchEvent(new Event("change", { bubbles: true }));
    await vi.waitFor(() =>
      expect(host.textContent).toContain("No results found"),
    );
    expect(run).toHaveBeenCalledWith(
      "notes",
      expect.objectContaining({ source: "records" }),
      expect.any(Function),
      expect.anything(),
    );
    expect(host.textContent).not.toContain("Updating search index");
    expect(host.textContent).not.toContain("Search coverage was limited");
    scope.value = "evidence";
    scope.dispatchEvent(new Event("change", { bubbles: true }));
    expect(host.textContent).toContain("Updating search index");
    expect(host.textContent).not.toContain("No results found");
    expect(run).toHaveBeenCalledTimes(1);
  } finally {
    dispose();
    host.remove();
  }
});

it("lets an investigator distinguish sampled text from failed or unavailable OCR", () => {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const inspect = vi.fn();
  const counts = {
    forensic: 1,
    legacy: 2,
    mail: 3,
    ocr: 4,
    ocr_empty: 5,
    ocr_unavailable: 6,
    ocr_failed: 7,
    ocr_skipped: 8,
  };
  const dispose = render(
    () => (
      <EvidenceCoverage
        coverage={{ status: "partial", counts, limited: 36 }}
        onInspect={inspect}
      />
    ),
    host,
  );
  try {
    expect(host.textContent).toContain("Verify OCR against the original");
    expect(host.textContent).toContain("Selected fields only");
    for (const key of Object.keys(counts)) {
      const details = host.querySelector("details")!;
      details.open = true;
      host
        .querySelector<HTMLButtonElement>(
          'button[title$="coverage:' + key + '"]',
        )!
        .click();
      expect(inspect).toHaveBeenLastCalledWith(key);
      expect(details.open).toBe(false);
    }
  } finally {
    dispose();
    host.remove();
  }
});
