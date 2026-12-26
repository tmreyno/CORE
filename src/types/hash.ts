// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * Shared hash system type definitions and constants.
 *
 * This local file remains as a compatibility wrapper so existing CORE-FFX
 * imports do not change while the implementation lives in @core-suite/types.
 */

import type { FileHashInfo as SharedFileHashInfo } from "@core-suite/types/hash";
import { HASH_ALGORITHM_MAP, type HashAlgorithmName } from "@core-suite/types/hash";
export * from "@core-suite/types/hash";
export type { HashHistoryEntry } from "./containerInfo";

const digestLengths: Record<HashAlgorithmName, number> = {
  MD5: 32, "SHA-1": 40, "SHA-256": 64, "SHA-512": 128,
  BLAKE3: 64, BLAKE2b: 128, XXH3: 32, XXH64: 16, CRC32: 8,
};

/** Match the native project reader's aliases and digest validation. */
export function projectDigestAlgorithm(label: string, value: string): HashAlgorithmName | undefined {
  const name = label.trim().toUpperCase();
  const aliases: Record<string, HashAlgorithmName> = {
    BLAKE2B: "BLAKE2b", XXHASH3: "XXH3", XXHASH64: "XXH64", "CRC-32": "CRC32",
  };
  const algorithm = HASH_ALGORITHM_MAP[name] ?? aliases[name];
  return algorithm && value.length === digestLengths[algorithm] && /^[0-9a-f]+$/i.test(value)
    ? algorithm : undefined;
}

/** Date.parse alone normalizes some impossible dates and accepts date-only strings. */
export function validHashInstant(value: string): boolean {
  const match = /^(\d{4}-\d{2}-\d{2})[T ](?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d(?:\.\d+)?(?:Z|[+-](?:[01]\d|2[0-3]):[0-5]\d)$/i.exec(value);
  if (!match || !Number.isFinite(Date.parse(value))) return false;
  const date = new Date(match[1] + "T00:00:00Z");
  return Number.isFinite(date.getTime()) && date.toISOString().slice(0, 10) === match[1];
}

/** Never infer a verification result, reference or time from a cache flag. */
export function recordedComparison(
  algorithm: string,
  digest: string,
  comparison?: { result: string; verified_against: string; verified_at: string },
) {
  if (!comparison || !projectDigestAlgorithm(algorithm, digest)) return;
  const { result, verified_at, verified_against } = comparison;
  const expected = verified_against?.trim();
  if (!expected || !projectDigestAlgorithm(algorithm, expected)) return;
  if (result !== "match" && result !== "mismatch") return;
  if ((result === "match") !== (expected.toLowerCase() === digest.toLowerCase())) return;
  if (!validHashInstant(verified_at)) return;
  return { result: result as "match" | "mismatch", verified_against: expected, verified_at };
}

export interface FileHashInfo extends SharedFileHashInfo {
  /** Session-only marker. A fresh computation replaces the whole record. */
  fromProjectCache?: boolean;
}
