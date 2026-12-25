import { expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { invoke } from "@tauri-apps/api/core";
import { Ad1EmbeddedCheck } from "./Ad1EmbeddedCheck";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

it("rechecks embedded files and clears the previous result on a read failure", async () => {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const dispose = render(() => <Ad1EmbeddedCheck path="/case/test.ad1" busy={false} />, container);
  try {
    vi.mocked(invoke).mockResolvedValueOnce({
      matched: 8, mismatched: 0, noDigest: 1, md5Checked: 8, sha1Checked: 7, examples: [],
    }).mockRejectedValueOnce("Missing AD2");
    const button = container.querySelector("button")!;
    button.click();
    expect(button.disabled).toBe(true);
    expect(invoke).toHaveBeenCalledWith("ad1_verify_embedded", { path: "/case/test.ad1" });
    await vi.waitFor(() => expect(container.textContent).toContain("8 matched"));
    expect(container.textContent).toContain("1 without a stored digest");
    expect(container.textContent).toContain("8 MD5 and 7 SHA-1");
    button.click();
    expect(container.textContent).not.toContain("8 matched");
    await vi.waitFor(() => expect(container.textContent).toContain("Verification incomplete. Missing AD2"));
  } finally {
    dispose();
    container.remove();
  }
});

it("distinguishes unreadable files from mismatches and clears the warning after recovery", async () => {
  const container = document.createElement("div");
  document.body.appendChild(container);
  const dispose = render(() => <Ad1EmbeddedCheck path="/case/disk.ad1" busy={false} />, container);
  try {
    const check = { matched: 24, mismatched: 0, noDigest: 0, md5Checked: 24, sha1Checked: 24, examples: [] };
    vi.mocked(invoke).mockResolvedValueOnce({
      ...check, unreadable: 1, readErrors: ["workspace.xml — corrupt deflate stream"],
    }).mockResolvedValueOnce({
      ...check, matched: 25, md5Checked: 25, sha1Checked: 25, unreadable: 0, readErrors: [],
    });
    const button = container.querySelector("button")!;
    button.click();
    await vi.waitFor(() => expect(container.textContent).toContain("Unreadable files — 1"));
    expect(container.textContent).toContain("workspace.xml — corrupt deflate stream");
    expect(container.textContent).toContain("24 matched · 0 mismatched");
    button.click();
    await vi.waitFor(() => expect(container.textContent).toContain("25 matched"));
    expect(container.textContent).not.toContain("Verification incomplete");
  } finally {
    dispose();
    container.remove();
  }
});
