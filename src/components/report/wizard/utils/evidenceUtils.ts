// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * Evidence Utilities - Helper functions for evidence grouping and detection
 */

import type { DiscoveredFile, ContainerInfo } from "../../../../types";
import { getDirname } from "../../../../utils/pathUtils";
import type { EvidenceType } from "../../types";
import type { EvidenceGroup } from "../types";
import type { FileHashInfo } from "../../../../types/hash";

type ReportStatus = { status: string; error?: string };

/** Project-wide summaries require an exact selection, including after a revision. */
export function hasFullEvidenceSelection(
  groups: readonly EvidenceGroup[],
  selected: ReadonlySet<string>,
): boolean {
  return groups.length > 0 && selected.size === groups.length &&
    groups.every(group => selected.has(group.primaryFile.path));
}

/** Assign IDs before filtering so references survive a selection change. */
export function reportSources(groups: readonly EvidenceGroup[]) {
  const byPath = new Map<string, string>();
  groups.forEach((group, index) => {
    const id = `EV${String(index + 1).padStart(3, "0")}`;
    for (const file of [group.primaryFile, ...group.segments]) {
      if (byPath.has(file.path) && byPath.get(file.path) !== id) {
        throw new Error("More than one evidence group claims the same source path.");
      }
      byPath.set(file.path, id);
    }
  });
  return (path: string) => byPath.get(path) ?? byPath.get(path.split("::", 1)[0]);
}

/** A primary-only discovery may be intentional. Explicit gaps or failed parts are not. */
export function reportGroupStatus(
  group: EvidenceGroup,
  statuses?: ReadonlyMap<string, ReportStatus>,
  unavailable?: ReadonlySet<string>,
): ReportStatus | undefined {
  if (unavailable?.has(group.primaryFile.path) || group.segments.some(segment => unavailable?.has(segment.path))) {
    return { status: "error", error: "Source unavailable" };
  }
  const primary = statuses?.get(group.primaryFile.path);
  for (const [index, segment] of group.segments.entries()) {
    const member = /\.(?:[el]x?|ad|s)(\d+)$/i.exec(segment.filename);
    if (member && Number(member[1]) !== index + 1) {
      return { status: "error", error: "Incomplete or ambiguous segment sequence" };
    }
    const status = statuses?.get(segment.path);
    if (segment.path !== group.primaryFile.path && status && /^(error|loading|hashing|verifying|cancelled|canceled|failed|incomplete|pending)$/.test(status.status)) {
      return { status: "error", error: `Segment ${segment.filename} — ${status.error || status.status}` };
    }
  }
  return primary;
}

/** Metadata reads can fail before hashing starts. Successful reads must not erase a failed verification. */
export function reportErrors(
  verification: ReadonlyMap<string, ReportStatus>,
  rows: ReadonlyMap<string, ReportStatus>,
): ReadonlyMap<string, ReportStatus> {
  const errors = new Map(verification);
  for (const [path, row] of rows) {
    if (row.status === "error") errors.set(path, row);
  }
  return errors;
}

/** Compressed EWF bytes on disk do not give the size of the acquired media. */
export function hasOnlyStoredSize(group: EvidenceGroup, info?: ContainerInfo): boolean {
  return /\.[el]x?01$/i.test(group.primaryFile.filename) && !(info?.e01?.total_size || info?.l01?.total_size);
}

/** A completed comparison may report a mismatch. Failed reads have no current digest. */
export function currentReportHash(
  result: FileHashInfo | undefined,
  info: ContainerInfo | undefined,
  status?: { status: string; error?: string },
): FileHashInfo | undefined {
  if (!result || result.fromProjectCache || info?.ad1?.missing_segments?.length) return;
  if (status && /^(loading|hashing|verifying|cancelled|canceled|failed|incomplete|pending)$/.test(status.status)) return;
  if (status?.status === "error" && !(result.verified === false && status.error === "Hash mismatch")) return;
  return result;
}

// =============================================================================
// EVIDENCE GROUPING
// =============================================================================

/**
 * Groups multi-segment container files by base name.
 * 
 * Forensic containers like E01, L01, AD1 can span multiple segments:
 * - E01 and Ex01 each form a separate segment series.
 * - L01: file.L01, file.L02, ...
 * - AD1: file.ad1, file.ad2, ...
 * 
 * This function groups segments together so they appear as a single evidence item.
 */
export function groupEvidenceFiles(files: DiscoveredFile[]): EvidenceGroup[] {
  // Map to group files by base name
  const groups = new Map<string, EvidenceGroup>();
  
  // Regex patterns for segment files
  const segmentPatterns = [
    // E01 format: .E01-.E99, .Ex00-.Ex99
    /^(.+)\.(E|Ex)(\d{2,})$/i,
    // L01 format: .L01-.L99, .Lx00-.Lx99
    /^(.+)\.(L|Lx)(\d{2,})$/i,
    // AD1 format: .ad1, .ad2, ...
    /^(.+)\.(ad)(\d+)$/i,
    // S01 format: .s01, .s02, ...
    /^(.+)\.(s)(\d{2,})$/i,
  ];
  
  for (const file of files) {
    let baseName: string | null = null;
    let segmentNum = 1;
    let family = "";
    
    // Check if this is a segment file
    for (const pattern of segmentPatterns) {
      const match = file.filename.match(pattern);
      if (match) {
        baseName = match[1];
        family = match[2].toLowerCase();
        segmentNum = parseInt(match[3], 10);
        break;
      }
    }
    
    // Use filename as base if not a segment
    if (!baseName) {
      baseName = file.filename.replace(/\.[^.]+$/, "");
    }
    
    // A standalone disk.ad must not be folded into the disk.ad1 segment set.
    const pathDir = getDirname(file.path) || "";
    const groupKey = JSON.stringify([pathDir, family, family ? baseName : file.filename]);
    
    if (!groups.has(groupKey)) {
      groups.set(groupKey, {
        primaryFile: file,
        segments: [],
        segmentCount: 0,
        totalSize: 0,
        baseName,
      });
    }
    
    const group = groups.get(groupKey)!;
    group.segments.push(file);
    group.segmentCount++;
    group.totalSize += file.size || 0;
    
    // Update primary file if this is segment 1 or earlier
    if (segmentNum === 1) {
      group.primaryFile = file;
    }
  }
  
  // Sort segments within each group and return
  return Array.from(groups.values()).map(group => ({
    ...group,
    segmentCount: Math.max(group.segmentCount, group.primaryFile.segment_count ?? 0),
    totalSize: group.primaryFile.total_segment_size ?? group.totalSize,
    segments: group.segments.sort((a, b) => a.filename.localeCompare(b.filename, undefined, { numeric: true })),
  }));
}

// =============================================================================
// EVIDENCE TYPE DETECTION
// =============================================================================

/**
 * Detects the evidence type based on filename and container type.
 */
export function reportEvidenceType(file: DiscoveredFile, info?: ContainerInfo): EvidenceType {
  // A container filename can suggest a medium but cannot establish one.
  return /\.(?:[el]x?0*1|ad1)$/i.test(file.filename) ? "ForensicImage" : detectEvidenceType(file, info);
}

export function detectEvidenceType(file: DiscoveredFile, _info?: ContainerInfo): EvidenceType {
  const name = file.filename.toLowerCase();
  const type = file.container_type.toLowerCase();
  
  if (name.includes("cloud") || name.includes("onedrive") || name.includes("gdrive")) return "CloudStorage";
  // A logical archive supplies no information about the physical medium.
  if (/^(zip|7z|rar|tar|gz|archive)$/i.test(type) || /\.(zip|7z|rar|tar|tgz|gz)$/i.test(name)) return "Other";

  // Mobile devices
  if (type.includes("ufed") || type.includes("cellebrite")) return "MobilePhone";
  if (name.includes("tablet") || name.includes("ipad")) return "Tablet";
  
  // Removable storage
  if (name.includes("usb") || name.includes("thumb")) return "UsbDrive";
  if (name.includes("external")) return "ExternalDrive";
  if (name.includes("ssd")) return "SSD";
  if (name.includes("sd") || name.includes("memory")) return "MemoryCard";
  
  // Fixed storage
  if (name.includes("laptop")) return "Laptop";
  if (name.includes("computer") || name.includes("desktop")) return "Computer";
  
  // Forensic formats
  if (type.includes("e01") || type.includes("ad1") || type.includes("l01")) return "ForensicImage";
  
  // Other media
  if (name.includes("dvd") || name.includes("cd") || name.includes("iso")) return "OpticalDisc";
  if (name.includes("pcap") || name.includes("network")) return "NetworkCapture";
  
  return "Other";
}

// =============================================================================
// DISPLAY HELPERS
// =============================================================================

/**
 * Gets a clean display name for a grouped evidence item.
 * For multi-segment containers, shows the base name with .X01 extension.
 */
export function getDisplayName(group: EvidenceGroup): string {
  if (/\.ad\d+$/i.test(group.primaryFile.filename)) return group.primaryFile.filename;
  if (group.segmentCount > 1) {
    // Remove segment extension to show clean base name
    const match = group.primaryFile.filename.match(/^(.+)\.(E|L|Ex|Lx|ad|s)\d{2,}$/i);
    if (match) {
      return `${match[1]}.${match[2].toUpperCase()}01`;
    }
  }
  return group.primaryFile.filename;
}

/** Discovery may return only the first segment. Prefer the actual header inventory. */
export function getSegmentLabel(group: EvidenceGroup, info?: ContainerInfo): string | undefined {
  const expected = info?.ad1?.segment?.segment_number;
  const missing = info?.ad1?.missing_segments?.length ?? 0;
  if (expected && missing) return `${Math.max(0, expected - missing)} of ${expected} segments available`;
  const count = info?.e01?.segment_count ?? info?.l01?.segment_count ?? expected ?? group.segmentCount;
  return count > 1 ? `${count} segments` : undefined;
}

/**
 * Gets the total size for display, preferring metadata over file size sum.
 */
export function getDisplaySize(
  group: EvidenceGroup,
  info?: ContainerInfo
): number | undefined {
  if (!info) return group.totalSize;
  
  const ewfInfo = info.e01 || info.l01;
  const ad1Info = info.ad1;
  
  // For segmented containers, use metadata's total_size (actual image size)
  return ewfInfo?.total_size ?? ad1Info?.total_size ?? group.totalSize;
}

/**
 * Gets acquisition date from container info if available.
 */
export function getAcquisitionDate(info?: ContainerInfo): string | undefined {
  if (!info) return undefined;
  
  const ewfInfo = info.e01 || info.l01;
  const ad1Info = info.ad1;
  
  return ewfInfo?.acquiry_date ?? ad1Info?.companion_log?.acquisition_date ?? undefined;
}
