import { render } from "solid-js/web";
import { afterEach, expect, it, vi } from "vitest";
import { SearchResultItem } from "./SearchResultItem";
import { SearchPanel } from "./SearchPanelComponent";
import { coverageLabel } from "./EvidenceCoverage";
import type { SearchResult } from "../types";

let dispose: () => void;
afterEach(() => {
  dispose?.();
  vi.unstubAllGlobals();
});

function renderHit(overrides: Partial<SearchResult> = {}) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const open = vi.fn();
  const result: SearchResult = {
    id: "hit-1",
    path: "/Documents/scan.pdf",
    name: "scan.pdf",
    containerPath: "/evidence/Disk.E01",
    containerType: "e01",
    isDir: false,
    score: 1,
    size: 123,
    coverage: "ocr",
    matchType: "content",
    matchContext: "Invoice <b>AMBERTRAIL</b>",
    ...overrides,
  };
  const unmount = render(
    () => <SearchResultItem result={result} isSelected={false} onSelect={open} onMouseEnter={vi.fn()} />,
    host,
  );
  dispose = () => {
    unmount();
    host.remove();
  };
  const button = (text: string) =>
    Array.from(host.querySelectorAll("button")).find((b) => b.textContent === text)!;
  return { host, open, button };
}

it("expands and copies the complete OCR excerpt without opening the original or rendering evidence markup", async () => {
  const writeText = vi.fn().mockResolvedValue(undefined);
  vi.stubGlobal("navigator", { clipboard: { writeText } });
  const longLine = "0123456789".repeat(200);
  const { host, open, button } = renderHit({
    matchContext: `&lt;b&gt;A&amp;B&lt;/b&gt; <b>AMBERTRAIL</b>\n<img src="x"> &#x27; &quot; &amp;lt;\n${longLine}`,
  });
  const plainText = `<b>A&B</b> AMBERTRAIL\n<img src="x"> ' " &lt;\n${longLine}`;
  expect(host.textContent).toContain(coverageLabel("ocr"));
  expect(host.querySelector("img, b, button button")).toBeNull();
  expect(host.querySelector("mark")?.textContent).toBe("AMBERTRAIL");
  const toggle = button("Show indexed excerpt");
  expect(toggle.getAttribute("aria-expanded")).toBe("false");
  toggle.click();
  expect(toggle.getAttribute("aria-expanded")).toBe("true");
  expect(host.textContent).toContain("OCR can misread characters");
  const body = document.getElementById(toggle.getAttribute("aria-controls")!)!;
  expect(body.textContent).toBe(plainText);
  expect(body.classList.contains("select-text")).toBe(true);
  expect(body.classList.contains("line-clamp-2")).toBe(false);
  button("Copy excerpt").click();
  await vi.waitFor(() => expect(host.textContent).toContain("Excerpt copied"));
  expect(writeText).toHaveBeenCalledWith(plainText);
  expect(open).not.toHaveBeenCalled();
  button("Open original").click();
  expect(open).toHaveBeenCalledOnce();
  toggle.click();
  expect(body.classList.contains("line-clamp-2")).toBe(true);
  expect(host.textContent).not.toContain("Excerpt copied");
});

it.each(["mail", "legacy", "forensic"])(
  "supports %s evidence, including a manual copy fallback",
  async (coverage) => {
    vi.stubGlobal("navigator", {});
    const { host, open, button } = renderHit({
      coverage,
      containerPath: "/case/files.ad1",
      containerType: "ad1",
      matchContext: "Stored <mark>text</mark>",
    });
    button("Show indexed excerpt").click();
    expect(host.textContent).toContain(coverageLabel(coverage));
    expect(host.textContent).toContain("Limited indexed text");
    expect(host.textContent).not.toContain("OCR can misread");
    expect(host.querySelector("mark")?.textContent).toBe("text");
    button("Copy excerpt").click();
    await vi.waitFor(() => expect(host.textContent).toContain("copy it manually"));
    expect(open).not.toHaveBeenCalled();
    host.querySelector("button")!.click();
    expect(open).toHaveBeenCalledOnce();
  },
);

it("identifies an artifact metadata excerpt even when the file body was unreadable", () => {
  const { host, button } = renderHit({ coverage: "unsupported", matchType: "artifact" });
  button("Show indexed excerpt").click();
  expect(host.textContent).toContain("Artifact metadata match");
  expect(host.textContent).toContain("Limited indexed text");
});

it("keeps coverage-only hits distinct from content matches with a missing snippet", () => {
  const { host, open } = renderHit({ matchType: "name", matchContext: undefined });
  expect(host.textContent).toContain(coverageLabel("ocr"));
  expect(host.textContent).not.toContain("Excerpt unavailable");
  expect(host.querySelector("[aria-expanded]")).toBeNull();
  host.querySelector("button")!.click();
  expect(open).toHaveBeenCalledOnce();
});

it("reports a missing content excerpt without offering a blank preview", () => {
  const { host } = renderHit({ matchContext: "  " });
  expect(host.textContent).toContain("Excerpt unavailable");
  expect(host.querySelector("[aria-expanded]")).toBeNull();
});

it("bookmarks an expanded mail hit in place and opens the original without another search", async () => {
  const hit: SearchResult = {
    id: "store-1",
    name: "archive.pst",
    path: "/Mail/archive.pst",
    containerPath: "/lab/mail.ad1",
    size: 8192,
    isDir: false,
    score: 1,
    coverage: "mail",
    matchType: "content",
    matchContext: "Subject: Invoice <b>AMBERTRAIL</b>",
  };
  const search = vi.fn(async () => [hit]);
  const close = vi.fn(),
    open = vi.fn(),
    bookmark = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  const unmount = render(
    () => (
      <SearchPanel
        isOpen
        initialQuery="AMBERTRAIL"
        onSearch={search}
        onClose={close}
        onSelectResult={open}
        onBookmarkResults={bookmark}
      />
    ),
    host,
  );
  dispose = () => {
    unmount();
    host.remove();
  };
  const button = (text: string) =>
    Array.from(host.querySelectorAll("button")).find((b) => b.textContent === text)!;
  await vi.waitFor(() => expect(button("Show indexed excerpt")).toBeDefined());
  button("Show indexed excerpt").click();
  host.querySelector<HTMLInputElement>('input[aria-label="Select archive.pst"]')!.click();
  button("Bookmark (1)").click();
  expect(bookmark).toHaveBeenCalledWith([hit], "AMBERTRAIL");
  expect(close).not.toHaveBeenCalled();
  expect(open).not.toHaveBeenCalled();
  button("Open original").click();
  expect(open).toHaveBeenCalledWith(hit);
  expect(close).toHaveBeenCalledOnce();
  expect(search).toHaveBeenCalledOnce();
});

it("allows inspection of a coverage sample without a keyword highlight", () => {
  const { host, button } = renderHit({ matchType: "preview", coverage: "mail", matchContext: "Review request" });
  button("Show indexed excerpt").click();
  expect(host.textContent).toContain("Review request");
  expect(host.querySelector("mark")).toBeNull();
});
