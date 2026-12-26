import { normalizeAlgorithm, algorithmsMatch } from "@/types/hash";
import type { HashAlgorithmName, StoredHashEntry } from "@/types/hash";

// =============================================================================
// Verification Helpers
// =============================================================================

/**
 * Determine verification status by comparing a computed hash against
 * stored hashes and hash history.
 *
 * @param computedHash - Newly computed hash value
 * @param algorithm - Algorithm used for computation
 * @param storedHashes - Stored hashes extracted with collectStoredHashes()
 * @param history - Previous hash history entries for the file
 * @returns Object with verified status, verifiedAgainst hash, and matching entry
 */
export function determineVerification(
  computedHash: string,
  algorithm: string,
  storedHashes: StoredHashEntry[],
  history: { source: string; hash: string; algorithm: string }[],
): {
  verified: boolean | null;
  verifiedAgainst: string | undefined;
  comparisonSource: "stored" | "history" | undefined;
} {
  // A matching companion must never hide a conflicting embedded value (or vice versa).
  const references = storedHashes.filter((stored) => algorithmsMatch(stored.algorithm, algorithm));
  if (references.length > 0) {
    const conflict = references.find((stored) => stored.hash.toLowerCase() !== computedHash.toLowerCase());
    return {
      verified: computedHash.length > 0 && !conflict,
      verifiedAgainst: (conflict ?? references[0]).hash,
      comparisonSource: "stored",
    };
  }

  // History matches are useful context, but they are not stored-hash verification.
  const matchingHistory = history.find(
    (h) => (h.source === "computed" || h.source === "verified") &&
      algorithmsMatch(h.algorithm, algorithm) && h.hash.toLowerCase() === computedHash.toLowerCase(),
  );

  if (matchingHistory) {
    return {
      verified: null,
      verifiedAgainst: matchingHistory.hash,
      comparisonSource: "history",
    };
  }

  return {
    verified: null,
    verifiedAgainst: undefined,
    comparisonSource: undefined,
  };
}

// =============================================================================
// Hash Comparison Utilities
// =============================================================================

/**
 * Compare two hash values accounting for algorithm naming variations.
 * Case-insensitive comparison with algorithm normalization.
 *
 * @param hash1 - First hash value
 * @param hash2 - Second hash value
 * @param algorithm1 - Algorithm for first hash
 * @param algorithm2 - Algorithm for second hash
 * @returns true if hashes match (same algorithm and value)
 */
export function compareHashes(
  hash1: string,
  hash2: string,
  algorithm1: string,
  algorithm2: string
): boolean {
  // Normalize algorithms for comparison
  if (!algorithmsMatch(algorithm1, algorithm2)) {
    return false;
  }

  // Case-insensitive hash comparison
  return hash1.toLowerCase() === hash2.toLowerCase();
}

/**
 * Find matching stored hash for a computed hash.
 * Returns the first stored hash that matches both algorithm and value.
 *
 * @param computedHash - Computed hash value
 * @param computedAlgorithm - Algorithm used for computed hash
 * @param storedHashes - Array of stored hashes to check
 * @returns Matching stored hash entry or null
 */
export function findMatchingStoredHash(
  computedHash: string,
  computedAlgorithm: HashAlgorithmName,
  storedHashes: StoredHashEntry[]
): StoredHashEntry | null {
  return (
    storedHashes.find((stored) =>
      compareHashes(
        computedHash,
        stored.hash,
        computedAlgorithm,
        stored.algorithm
      )
    ) || null
  );
}

/**
 * Check if stored hashes contain a specific algorithm.
 *
 * @param storedHashes - Array of stored hashes
 * @param algorithm - Algorithm to check for
 * @returns true if algorithm is present in stored hashes
 */
export function hasStoredHashForAlgorithm(
  storedHashes: StoredHashEntry[],
  algorithm: HashAlgorithmName
): boolean {
  return storedHashes.some((stored) =>
    algorithmsMatch(stored.algorithm, algorithm)
  );
}

// =============================================================================
// Deduplication Utilities
// =============================================================================

/**
 * Deduplicate stored hashes by algorithm.
 * If multiple hashes exist for the same algorithm, keeps the first one.
 *
 * @param hashes - Array of stored hash entries (may contain duplicates)
 * @returns Deduplicated array
 */
export function deduplicateStoredHashes(
  hashes: StoredHashEntry[]
): StoredHashEntry[] {
  const seen = new Set<string>();
  const deduplicated: StoredHashEntry[] = [];

  for (const hash of hashes) {
    const normalized = normalizeAlgorithm(hash.algorithm);
    if (!seen.has(normalized)) {
      seen.add(normalized);
      deduplicated.push({
        ...hash,
        algorithm: normalized, // Use normalized algorithm name
      });
    }
  }

  return deduplicated;
}

/**
 * Group stored hashes by algorithm.
 * Returns a map of normalized algorithm names to their hash entries.
 *
 * @param hashes - Array of stored hash entries
 * @returns Record mapping algorithm names to hash entries
 */
export function groupHashesByAlgorithm(
  hashes: StoredHashEntry[]
): Record<string, StoredHashEntry[]> {
  const groups: Record<string, StoredHashEntry[]> = {};

  for (const hash of hashes) {
    const normalized = normalizeAlgorithm(hash.algorithm);
    if (!groups[normalized]) {
      groups[normalized] = [];
    }
    groups[normalized].push({
      ...hash,
      algorithm: normalized,
    });
  }

  return groups;
}
