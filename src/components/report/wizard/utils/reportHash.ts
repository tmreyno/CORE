import type { HashAlgorithmType, HashValue } from "../../types";
import type { FileHashInfo } from "../../../../types/hash";
import type { StoredHash } from "../../../../types/containerInfo";

const lengths: Record<HashAlgorithmType, number> = {
  MD5: 32, SHA1: 40, SHA256: 64, SHA512: 128,
  Blake2b: 128, Blake3: 64, XXH3: 32, XXH64: 16,
};

/** Unknown algorithms must never be silently relabelled as SHA-256. */
export function reportAlgorithm(name: string, value: string): HashAlgorithmType {
  const normalized = name.trim().toUpperCase().replace(/^SHA-/, "SHA")
    .replace(/^BLAKE2$/, "BLAKE2B").replace(/^XXHASH/, "XXH");
  const algorithm = (Object.keys(lengths) as HashAlgorithmType[])
    .find(candidate => candidate.toUpperCase() === normalized);
  if (!algorithm || value.length !== lengths[algorithm] || !/^[a-f\d]+$/i.test(value)) {
    throw new Error(`Invalid or unsupported ${name} digest in report.`);
  }
  return algorithm;
}

/** A container can have several stored references before any hash run.
 * Never promote a stored status or timestamp to a current calculation. */
export function acquisitionReferences(
  headers: readonly StoredHash[], comparison: readonly HashValue[], id: string, path: string,
) {
  const hashes = [...comparison];
  let invalid = 0;
  let conflict = false;
  for (const header of headers) {
    let algorithm: HashAlgorithmType;
    try {
      algorithm = reportAlgorithm(header.algorithm, header.hash);
    } catch {
      invalid++;
      continue;
    }
    const same = hashes.filter(h => h.algorithm === algorithm);
    if (same.some(h => h.value.toLowerCase() === header.hash.toLowerCase())) continue;
    if (same.length) conflict = true;
    const reference = {
      item: path, algorithm, value: header.hash, source_id: id,
      source_ref: { evidence_id: id, container_path: path, origin: "EWF stored reference" },
    };
    hashes.push(reference);
  }
  return { hashes, invalid, conflict };
}

export function reportDigest(hash: FileHashInfo, id: string, path: string, timestamps: boolean) {
  const algorithm = reportAlgorithm(hash.algorithm, hash.hash);
  const expected = hash.verifiedAgainst;
  if (expected !== undefined) {
    reportAlgorithm(algorithm, expected);
    if (hash.verified != null && hash.verified !== (hash.hash.toLowerCase() === expected.toLowerCase())) {
      throw new Error(`Conflicting ${algorithm} comparison for ${id}.`);
    }
  }
  // Keep comparisons with a prior run distinct from acquisition verification.
  const attribution = {
    source_id: id,
    source_ref: {
      evidence_id: id,
      container_path: path,
      comparison_source: hash.comparisonSource,
      expected_hash: expected,
    },
  };
  const computed = {
    ...attribution, algorithm, value: hash.hash,
    verified: hash.comparisonSource === "history" && hash.verified ? undefined : hash.verified ?? undefined,
  };
  const timestamp = timestamps ? hash.computedAt : undefined;
  return {
    record: { ...computed, item_reference: path, timestamp },
    verification: { ...computed, item: path, computed_at: timestamp },
    acquisition: hash.comparisonSource === "stored" && expected
      ? [{ ...attribution, item: path, algorithm, value: expected }] : [],
  };
}
