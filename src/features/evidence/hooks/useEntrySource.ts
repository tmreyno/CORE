// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * useEntrySource - Unified data reading from various evidence sources
 * 
 * This hook provides a consistent interface for reading bytes/text from:
 * - Regular disk files (DiscoveredFile)
 * - AD1 container entries
 * - VFS entries (E01/Raw filesystem)
 * - Archive entries (ZIP, 7z, TAR, etc.)
 * - Nested archive entries
 * 
 * Used by HexViewer, TextViewer, and other content viewers.
 */

import type { DiscoveredFile } from "@/types";
import type { SelectedEntry } from "../components/EvidenceTree/types";
import { commands } from "@/api/commands";
import { buildEvidenceSourceInput } from "@/features/collections/components/evidenceSourceInput";
import { isTauri } from "@/utils/platform";

/**
 * Result of reading bytes from a source
 */
export interface ByteReadResult {
  bytes: number[];
  bytesRead: number;
  totalSize: number;
}

/**
 * Result of reading text from a source
 */
export interface TextReadResult {
  text: string;
  bytesRead: number;
  totalSize: number;
}

/**
 * Read bytes from any source: disk file, AD1 container entry, VFS entry, or archive entry
 */
export async function readBytesFromSource(
  file: DiscoveredFile | null,
  entry: SelectedEntry | undefined,
  offset: number,
  size: number
): Promise<ByteReadResult> {
  if (!isTauri) {
    throw new Error("Evidence content viewing is available in the desktop app.");
  }

  const source = buildEvidenceSourceInput(file, entry);
  if (!source) throw new Error("No file or entry provided");

  const chunk = await commands.viewer.readBinarySourceBase64Chunk(source, offset, size);
  return {
    bytes: base64ToBytes(chunk.data),
    bytesRead: chunk.bytesRead,
    totalSize: chunk.totalSize,
  };
}

/**
 * Read text from any source: disk file, AD1 container entry, VFS entry, or archive entry
 */
export async function readTextFromSource(
  file: DiscoveredFile | null,
  entry: SelectedEntry | undefined,
  offset: number,
  maxChars: number
): Promise<TextReadResult> {
  if (!isTauri) {
    throw new Error("Evidence content viewing is available in the desktop app.");
  }

  const source = buildEvidenceSourceInput(file, entry);
  if (!source) throw new Error("No file or entry provided");

  const chunk = await commands.viewer.readTextSource(source, offset, maxChars);
  return {
    text: chunk.text,
    bytesRead: chunk.bytesRead,
    totalSize: chunk.totalSize,
  };
}

/**
 * Get a unique source key for change detection (memoization/effect dependencies)
 */
export function getSourceKey(
  file: DiscoveredFile | null | undefined,
  entry: SelectedEntry | undefined
): string | null {
  const source = buildEvidenceSourceInput(file ?? null, entry);
  if (!source) return null;

  const parts = [
    source.containerType ?? "",
    source.path ?? "",
    source.containerPath ?? "",
    source.nestedArchivePath ?? "",
    source.entryPath ?? "",
    source.size ?? "",
    source.dataAddr ?? "",
    source.itemAddr ?? "",
  ];

  return `${entry ? "entry" : "file"}:${parts.map(encodeKeyPart).join(":")}`;
}

/**
 * Get the display filename from any source
 */
export function getSourceFilename(
  file: DiscoveredFile | null | undefined,
  entry: SelectedEntry | undefined
): string {
  if (entry) return entry.name;
  if (file) return file.filename;
  return "";
}

function base64ToBytes(data: string): number[] {
  const binaryString = atob(data);
  const bytes = new Array<number>(binaryString.length);
  for (let i = 0; i < binaryString.length; i++) {
    bytes[i] = binaryString.charCodeAt(i);
  }
  return bytes;
}

function encodeKeyPart(value: string | number): string {
  return encodeURIComponent(String(value));
}
