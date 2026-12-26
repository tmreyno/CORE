import { createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, expect, it, vi } from "vitest";
import type { ContainerInfo, DiscoveredFile } from "../../types";
import type { FileHashInfo } from "../../types/hash";
import { AcquisitionCheck, acquisitionLabel, type AcquisitionCheckProps } from "./AcquisitionCheck";

const file: DiscoveredFile = {
  path: "/case/data.ad1",
  filename: "data.ad1",
  container_type: "ad1",
  size: 500,
};
const e01 = { ...file, path: "/case/pc.E01", filename: "pc.E01", container_type: "e01" };
const md5 = "b".repeat(32);
const sha1 = "a".repeat(40);
const sha256 = "7".repeat(64);
const verified: FileHashInfo = {
  algorithm: "SHA-1",
  hash: sha1,
  verified: true,
  verifiedAgainst: sha1.toUpperCase(),
  comparisonSource: "stored",
};
let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
});

function mount(props: Partial<AcquisitionCheckProps> = {}) {
  const onVerify = vi.fn();
  const [state, set] = createSignal<AcquisitionCheckProps>({
    file,
    algorithm: "SHA-256",
    stale: false,
    busy: false,
    onVerify,
    ...props,
  });
  const host = document.body.appendChild(document.createElement("div"));
  const unmount = render(() => <AcquisitionCheck {...state()} />, host);
  dispose = () => {
    unmount();
    host.remove();
  };
  const select = host.querySelector("select")!;
  const action = host.querySelector("button")!;
  return {
    host,
    select,
    action,
    onVerify,
    update: (change: Partial<AcquisitionCheckProps>) => set((current) => ({ ...current, ...change })),
    choose: (algorithm: string) => {
      select.value = algorithm;
      select.dispatchEvent(new Event("change", { bubbles: true }));
    },
  };
}

it("keeps historical comparisons, interrupted checks and changes separate from a live match", () => {
  const label = (changes: Partial<FileHashInfo>, error?: string, stale = false) =>
    acquisitionLabel(file, { ...verified, ...changes }, error, stale);
  expect(label({})).toBe("Stored hash matches");
  expect(label({ fromProjectCache: true })).toBe("Saved hash · recheck");
  expect(label({ comparisonSource: "history", verified: null })).toBe("Prior calculation matches");
  expect(label({ verifiedAgainst: undefined })).toBe("No stored comparison");
  expect(label({ verified: false }, "Hash mismatch")).toBe("Hash mismatch");
  expect(label({}, "Embedded SHA1 mismatch")).toBe("Hash mismatch");
  expect(label({}, "Missing part")).toBe("Check incomplete");
  expect(label({}, undefined, true)).toBe("Recheck required");
  expect(label({ hash: "bad" })).toBe("Invalid digest");
});

it("uses the FTK reference and shows acquisition coverage warnings separately from the result", () => {
  const { host, action, select, choose, onVerify, update } = mount({
    info: {
      ad1: {
        segment: { segment_number: 16 },
        companion_log: {
          logged_segments: 1,
          omitted_count: 1,
          sha1_hash: sha1,
          md5_hash: md5,
        },
      },
    } as ContainerInfo,
  });
  expect(host.textContent).toContain("FTK could not acquire 1 item");
  expect(host.textContent).toContain("1 original segment");
  expect(select.value).toBe("SHA-1");
  expect(action.textContent).toBe("Verify SHA-1");
  action.click();
  expect(onVerify).toHaveBeenCalledWith("SHA-1");
  choose("SHA-256");
  expect(action.textContent).toBe("Calculate SHA-256");
  expect(host.textContent).toContain("Physical segments in order");
  action.click();
  expect(onVerify).toHaveBeenLastCalledWith("SHA-256");
  update({
    info: { ad1: { companion_log: { sha256_hash: sha256 } } } as ContainerInfo,
    hash: { ...verified, algorithm: "SHA-256", hash: sha256, verifiedAgainst: sha256 },
    busy: true,
  });
  expect(host.textContent).toContain("Physical checksum matches");
  expect(select.disabled).toBe(true);
  expect(action.disabled).toBe(true);
});

it("reacts to loaded E01 metadata and a source change without carrying the AD1 choice", () => {
  const { host, select, action, update, choose } = mount();
  expect(host.textContent).toContain("Reference metadata unavailable");
  choose("MD5");
  update({ file: e01 });
  expect(select.value).toBe("SHA-256");
  update({
    info: {
      e01: {
        stored_hashes: [
          { algorithm: "md5", hash: md5 },
          { algorithm: "SHA1", hash: sha1 },
        ],
      },
    } as ContainerInfo,
  });
  expect(host.textContent).toContain("Decoded image data");
  expect(select.value).toBe("SHA-1");
  expect(action.textContent).toBe("Verify SHA-1");
  update({ hash: { ...verified, fromProjectCache: true } });
  expect(host.textContent).toContain("Saved hash · recheck");
  update({ hash: verified });
  expect(host.textContent).toContain("Stored hash matches");
  update({ error: "Read failed at offset 124" });
  expect(host.textContent).toContain("Check incomplete");
  expect(host.textContent).toContain("Read failed at offset 124");
  expect(host.textContent).not.toContain("Stored hash matches");
});

it("shows disagreeing stored references and preserves both values", () => {
  const other = "f".repeat(40);
  const { host } = mount({
    file: e01,
    hash: { ...verified, verified: false, verifiedAgainst: other },
    info: {
      e01: { stored_hashes: [{ algorithm: "SHA-1", hash: sha1 }] },
      companion_log: { stored_hashes: [{ algorithm: "SHA1", hash: other }] },
    } as ContainerInfo,
  });
  expect(host.textContent).toContain("Hash mismatch");
  expect(host.textContent).toContain("references disagree");
  expect(host.textContent).toContain(sha1);
  expect(host.textContent).toContain(other);
});

it("requires another check after replacement of the companion log", () => {
  const { host, update } = mount({
    hash: verified,
    info: { ad1: { companion_log: { sha1_hash: sha1 } } } as ContainerInfo,
  });
  expect(host.textContent).toContain("Stored hash matches");
  update({ info: { ad1: { companion_log: { sha1_hash: "4".repeat(40) } } } as ContainerInfo });
  expect(host.textContent).toContain("Recheck required");
  expect(host.textContent).not.toContain("Stored hash matches");
  expect(host.textContent).toContain("differs from the last comparison");
});

it("withdraws a live match when its stored reference disappears, even if other algorithms remain", () => {
  const { host, update } = mount({
    hash: verified,
    info: { ad1: { companion_log: { sha1_hash: sha1, md5_hash: md5 } } } as ContainerInfo,
  });
  expect(host.textContent).toContain("Stored hash matches");
  for (const info of [{ ad1: { companion_log: { md5_hash: md5 } } }, {}, undefined]) {
    update({ info: info as ContainerInfo | undefined });
    expect(host.textContent).toContain("Recheck required");
    expect(host.textContent).toContain("previous SHA-1 reference is unavailable");
    expect(host.textContent).not.toContain("Stored hash matches");
  }
});
