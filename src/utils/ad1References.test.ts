import { describe, expect, it } from "vitest";
import type { Ad1Info, ContainerInfo } from "../types/containerInfo";
import { additionalAd1References, ad1AcquisitionWarnings } from "./ad1References";

describe("FTK log references", () => {
  it("displays an acquisition once and preserves a conflicting checksum", () => {
    const info = {
      ad1: { companion_log: { md5_hash: "aaaa", sha1_hash: "abcd" } },
      companion_log: { stored_hashes: [
        { algorithm: "MD5", hash: "bbbb" }, { algorithm: "SHA1", hash: "ABCD" },
      ] },
    } as unknown as ContainerInfo;
    expect(additionalAd1References(info)).toEqual([
      { algorithm: "MD5", hash: "aaaa", timestamp: null },
    ]);
  });
});

describe("FTK acquisition coverage", () => {
  it("keeps omissions and segment layout warnings separate from hash status", () => {
    const info = {
      segment: { segment_number: 16 },
      companion_log: { omitted_count: 1, omitted_examples: ["System Volume Information"], logged_segments: 1 },
    } as Ad1Info;
    const warnings = ad1AcquisitionWarnings(info);
    expect(warnings).toHaveLength(2);
    expect(warnings[0]).toContain("System Volume Information");
    expect(warnings[1]).toContain("1 original segment. This image declares 16");
    expect(ad1AcquisitionWarnings({ ...info, companion_log: { logged_segments: 16 } })).toEqual([]);
  });
});
