import { expect, it, vi } from "vitest";
import { mockInvoke } from "../../__tests__/setup";
import { buildEvidenceContext, containerToInput, createEvidenceFromContainer, extractEvidenceFromContainers } from "../api";
import { generateReport, exportAsJson, exportAsMarkdown } from "../generator";
import type { ContainerInfo } from "../../types";
import type { FileHashInfo } from "../../types/hash";

vi.mock("../../utils/platform", async original => ({
  ...(await original<typeof import("../../utils/platform")>()), isTauri: true,
}));

const file = { path: "/a/disk.L01", filename: "disk.L01", container_type: "l01", size: 12 };
const timestamp = "2026-04-21T15:27:42-08:00";
const reference = "a".repeat(64);
const verified = { algorithm: "SHA256", hash: reference, verified: true, computedAt: timestamp };
const source = {
  container: "l01", l01: {
    case_number: "Case A", evidence_number: "Exhibit A", examiner_name: "Acquirer", model: "Disk",
    total_size: 85899345920, acquiry_date: "2001-11-12 10:02:33",
    stored_hashes: [{ algorithm: "SHA-256", hash: reference, timestamp, verified: true }],
  },
} as unknown as ContainerInfo;

function report(hash?: FileHashInfo, info = source) {
  return generateReport({
    files: [file], fileInfoMap: new Map([[file.path, info]]), workingDirectory: "/a",
    fileHashMap: new Map<string, FileHashInfo>([["/b/disk.L01", verified], ...(hash ? [[file.path, hash] as const] : [])]),
  });
}

it("preserves stored-only records, source identity and unknown session times", () => {
  const result = report();
  expect(result.session).toMatchObject({ startedAt: "", filesProcessed: 0 });
  expect(result.hashes[0]).toMatchObject({ computedAt: "", sourceTimestamp: timestamp, verified: null });
  const md = exportAsMarkdown(result);
  for (const field of ["Stored only", file.path, "Exhibit A", "Case A", "85899345920", timestamp, reference.toUpperCase()]) {
    expect(md).toContain(field);
  }
  expect(md).not.toContain("✓ VERIFIED");
  expect(result.evidence[0].device?.model).toBe("Disk");
});

it("reports only supported, consistent computed matches and retains timestamps", () => {
  expect(report(verified).hashes[0]).toMatchObject({ computedAt: timestamp, verified: true });
  expect(report({ ...verified, fromProjectCache: true }).hashes[0].computedHash).toBe("");
  expect(report({ ...verified, comparisonSource: "history" }).hashes[0].verified).toBeNull();
  expect(report(verified, { container: "raw" }).hashes[0].verified).toBeNull();
  const mismatch = { ...verified, hash: "b".repeat(64) };
  const result = report(mismatch);
  expect(result.hashes[0].verified).toBe(false);
  result.hashes[0].verified = true;
  expect(JSON.parse(exportAsJson(result)).hashes[0].verified).toBe(false);
  expect(exportAsMarkdown(result)).toContain("MISMATCH");
  const input = containerToInput(file, source, mismatch);
  expect(input.stored_hashes?.[0].verified).toBeUndefined();
  expect(input.computed_hash?.verified).toBe(false);
  expect(containerToInput(file, source, { ...verified, fromProjectCache: true }).computed_hash).toBeUndefined();
});

it("does not turn UFED member hashes into whole-container comparisons", () => {
  const info = { container: "ufed", ufed: { stored_hashes: [{ algorithm: "SHA256", hash: reference, filename: "member.jpg" }] } } as unknown as ContainerInfo;
  const result = report(verified, info);
  expect(result.hashes).toHaveLength(2);
  expect(result.hashes.every(hash => hash.verified === null)).toBe(true);
  expect(exportAsMarkdown(result)).toContain("member.jpg");
  expect(containerToInput(file, info, verified).stored_hashes).toBeUndefined();
});

it("keeps stored and calculated values separate in the narrative context", () => {
  const digest = { item: file.filename, source_id: file.path, algorithm: "SHA256", value: reference, verified: true };
  const context = buildEvidenceContext([{
    evidence_id: "EV004", evidence_type: "ForensicImage", description: "Test",
    acquisition_hashes: [digest], verification_hashes: [{ ...digest, value: "b".repeat(64), computed_at: timestamp }],
  }]);
  expect(context).toContain("(mismatch)");
  expect(context).toContain(timestamp);
  expect(context).not.toContain("(verified)");
});

it("rechecks caller-supplied verification flags at both native boundaries", async () => {
  const raw = {
    ...file,
    stored_hashes: [{ algorithm: "SHA256", hash: reference, verified: true }],
    computed_hash: { algorithm: "SHA-256", hash: "c".repeat(64), verified: true },
  };
  await extractEvidenceFromContainers([raw]);
  await createEvidenceFromContainer(raw, "EV1");
  const expected = expect.objectContaining({
    computed_hash: expect.objectContaining({ verified: false }),
    stored_hashes: [{ algorithm: "SHA256", hash: reference }],
  });
  expect(mockInvoke).toHaveBeenCalledWith("extract_evidence_from_containers", { containers: [expected] });
  expect(mockInvoke).toHaveBeenCalledWith("create_evidence_from_container", { container: expected, evidenceId: "EV1" });
  expect(raw.computed_hash.verified).toBe(true);
});
