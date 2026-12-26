// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * Hash Utilities
 * 
 * Shared utility functions for hash management across different container types.
 * Consolidates duplicate logic for stored hash extraction, progress monitoring,
 * and type-specific hashing operations.
 */

import { additionalAd1References } from "@/utils/ad1References";
import * as commonNative from "@/api/native";
import * as native from "@/features/hashing/api/native";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { logger } from "@/utils/logger";
const log = logger.scope('hashUtils');
import { isTauri } from "@/utils/platform";
import type {
  StoredHashEntry,
  HashProgressEvent,
  HashAlgorithmName,
} from "@/types/hash";
import { normalizeAlgorithm } from "@/types/hash";
import type { ContainerInfo } from "@/types";
import { getBasename } from "@/utils";

// =============================================================================
// Stored Hash Extraction
// =============================================================================

/**
 * Extract stored hashes from EWF containers (E01/Ex01/L01/Lx01).
 * Uses ewf_info command to retrieve MD5/SHA1/SHA256 hashes from segment metadata.
 *
 * @param path - Path to EWF container
 * @returns Array of stored hash entries
 */
export async function extractEwfStoredHashes(
  path: string
): Promise<StoredHashEntry[]> {
  if (!isTauri) {
    void path;
    return [];
  }

  try {
    const info = await native.ewfInfo<{
      md5?: string;
      sha1?: string;
      sha256?: string;
    }>({ path });

    const hashes: StoredHashEntry[] = [];

    if (info.md5) {
      hashes.push({
        algorithm: "MD5",
        hash: info.md5.toUpperCase(),
        source: "container",
      });
    }
    if (info.sha1) {
      hashes.push({
        algorithm: "SHA-1",
        hash: info.sha1.toUpperCase(),
        source: "container",
      });
    }
    if (info.sha256) {
      hashes.push({
        algorithm: "SHA-256",
        hash: info.sha256.toUpperCase(),
        source: "container",
      });
    }

    return hashes;
  } catch (error) {
    log.error("Error:", error);
    return [];
  }
}

/**
 * Extract stored hashes from AD1 containers.
 * Uses logical_info command to retrieve stored hash metadata.
 * 
 * @param path - Path to AD1 container
 * @returns Array of stored hash entries
 */
export async function extractAd1StoredHashes(
  path: string
): Promise<StoredHashEntry[]> {
  if (!isTauri) {
    void path;
    return [];
  }

  try {
    const info = await commonNative.logicalInfo<{
      stored_hash?: {
        algorithm: string;
        hash: string;
      };
    }>({ inputPath: path, includeTree: false });

    const hashes: StoredHashEntry[] = [];

    if (info.stored_hash?.algorithm && info.stored_hash?.hash) {
      hashes.push({
        algorithm: normalizeAlgorithm(info.stored_hash.algorithm),
        hash: info.stored_hash.hash.toUpperCase(),
        source: "container",
      });
    }

    return hashes;
  } catch (error) {
    log.error("Error:", error);
    return [];
  }
}

/**
 * Extract stored hashes from UFED containers.
 * Uses ufed_info command to retrieve metadata hashes.
 * 
 * @param path - Path to UFED container
 * @returns Array of stored hash entries
 */
export async function extractUfedStoredHashes(
  path: string
): Promise<StoredHashEntry[]> {
  if (!isTauri) {
    void path;
    return [];
  }

  try {
    const info = await native.ufedInfo<{
      stored_hash?: {
        algorithm: string;
        hash: string;
      };
    }>({ path });

    const hashes: StoredHashEntry[] = [];

    if (info.stored_hash?.algorithm && info.stored_hash?.hash) {
      hashes.push({
        algorithm: normalizeAlgorithm(info.stored_hash.algorithm),
        hash: info.stored_hash.hash.toUpperCase(),
        source: "container",
      });
    }

    return hashes;
  } catch (error) {
    log.error("Error:", error);
    return [];
  }
}

/**
 * Unified stored hash extractor for all container types.
 * Routes to appropriate extraction function based on file extension.
 * 
 * @param path - Path to container file
 * @param extension - File extension (lowercase)
 * @returns Array of stored hash entries
 */
export async function extractStoredHashes(
  path: string,
  extension: string
): Promise<StoredHashEntry[]> {
  const ext = extension.toLowerCase();

  switch (ext) {
    case "e01":
    case "ex01":
    case "l01":
    case "lx01":
      return extractEwfStoredHashes(path);

    case "ad1":
      return extractAd1StoredHashes(path);

    case "ufed":
    case "ufd":
      return extractUfedStoredHashes(path);

    default:
      log.debug(`No stored hashes for extension: ${ext}`);
      return [];
  }
}

// =============================================================================
// Progress Event Handling
// =============================================================================

/**
 * Set up progress event listener for hash operations.
 * Handles progress updates and provides cleanup function.
 * 
 * @param eventName - Name of the progress event (e.g., "hash-progress")
 * @param onProgress - Callback for progress updates
 * @returns Cleanup function to unlisten
 */
export async function setupProgressListener(
  eventName: string,
  onProgress: (event: HashProgressEvent) => void
): Promise<UnlistenFn> {
  if (!isTauri) {
    void eventName;
    void onProgress;
    return () => {};
  }

  const unlisten = await listen<HashProgressEvent>(eventName, (event) => {
    onProgress(event.payload);
  });

  return unlisten;
}

// =============================================================================
// Hash Computation by Container Type
// =============================================================================

/**
 * Hash EWF container (E01/Ex01/L01/Lx01) using EWF-aware hashing.
 *
 * @param path - Path to EWF file
 * @param algorithm - Hash algorithm to use
 * @returns Computed hash string (uppercase hex)
 */
async function hashEwfContainer(
  path: string,
  algorithm: HashAlgorithmName
): Promise<string> {
  if (!isTauri) {
    void path;
    void algorithm;
    throw new Error("EWF hashing is available in the desktop app.");
  }

  const result = await native.e01V3Verify({
    inputPath: path,
    algorithm,
  });
  return result.toUpperCase();
}

/**
 * Hash AD1 container using AccessData-aware segment hashing.
 *
 * @param path - Path to AD1 file
 * @param algorithm - Hash algorithm to use
 * @returns Computed hash string (uppercase hex)
 */
async function hashAd1Container(
  path: string,
  algorithm: HashAlgorithmName
): Promise<string> {
  if (!isTauri) {
    void path;
    void algorithm;
    throw new Error("AD1 hashing is available in the desktop app.");
  }

  const result = await native.ad1HashSegments({
    inputPath: path,
    algorithm,
  });
  return result.toUpperCase();
}

/**
 * Hash any file directly (raw bytes). Used for Raw/DD/UFED/archives.
 *
 * @param path - Path to file
 * @param algorithm - Hash algorithm to use
 * @returns Computed hash string (uppercase hex)
 */
async function hashFileDirectly(
  path: string,
  algorithm: HashAlgorithmName
): Promise<string> {
  if (!isTauri) {
    void path;
    void algorithm;
    throw new Error("File hashing is available in the desktop app.");
  }

  const result = await native.rawVerify({
    inputPath: path,
    algorithm,
  });
  return result.toUpperCase();
}

/**
 * Unified hash computation for all container types.
 * Routes to appropriate hashing function based on file extension.
 * 
 * @param path - Path to container file
 * @param extension - File extension (lowercase)
 * @param algorithm - Hash algorithm to use
 * @returns Computed hash string (uppercase hex)
 */
export async function hashContainer(
  path: string,
  extension: string,
  algorithm: HashAlgorithmName
): Promise<string> {
  const ext = extension.toLowerCase();

  switch (ext) {
    case "e01":
    case "ex01":
    case "l01":
    case "lx01":
      return hashEwfContainer(path, algorithm);

    case "ad1":
      return hashAd1Container(path, algorithm);

    default:
      return hashFileDirectly(path, algorithm);
  }
}

// =============================================================================
// Stored Hash Collection from ContainerInfo
// =============================================================================

/**
 * Collect ALL stored hashes from a ContainerInfo for a given file path.
 *
 * Gathers hashes from every source:
 *   - E01/L01 segment metadata (stored_hashes array)
 *   - Companion log hashes
 *   - AD1 companion log (md5_hash, sha1_hash, sha256_hash)
 *   - UFED stored hashes (matched by filename)
 *
 * This replaces the ~40-line stored hash collection block that was
 * previously duplicated in both hashSingleFile and hashSelectedFiles.
 *
 * @param filePath - Full path to the evidence file
 * @param info - ContainerInfo for the file (may be undefined)
 * @returns Unified array of StoredHashEntry
 */
export function collectStoredHashes(
  filePath: string,
  info: ContainerInfo | undefined,
): StoredHashEntry[] {
  const stored: StoredHashEntry[] = [];

  // E01 stored hashes
  if (info?.e01?.stored_hashes) {
    for (const sh of info.e01.stored_hashes) {
      stored.push({ algorithm: sh.algorithm, hash: sh.hash, source: "container" });
    }
  }

  // L01 stored hashes
  if (info?.l01?.stored_hashes) {
    for (const sh of info.l01.stored_hashes) {
      stored.push({ algorithm: sh.algorithm, hash: sh.hash, source: "container" });
    }
  }

  // Companion log stored hashes
  if (info?.companion_log?.stored_hashes) {
    for (const sh of info.companion_log.stored_hashes) {
      stored.push({ algorithm: sh.algorithm, hash: sh.hash, source: "companion" });
    }
  }

  for (const { algorithm, hash } of additionalAd1References(info)) {
    stored.push({ algorithm, hash, source: "companion" });
  }

  // UFED stored hashes (match by filename)
  if (info?.ufed?.stored_hashes) {
    const fileName = getBasename(filePath);
    const ufedMatch = info.ufed.stored_hashes.find(
      (sh) => sh.filename.toLowerCase() === fileName.toLowerCase(),
    );
    if (ufedMatch) {
      stored.push({
        algorithm: ufedMatch.algorithm,
        hash: ufedMatch.hash,
        source: "container",
        filename: ufedMatch.filename,
      });
    }
  }

  return stored;
}

export * from "@/features/verification";
