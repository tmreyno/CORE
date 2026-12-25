// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { describe, it, expect } from "vitest";
import type { TimelineEvent } from "../../types";
import type { ActivityLogEntry, ActivityCategory } from "../../../../types/project";

function activityLogToTimeline(activityLog: ActivityLogEntry[]): TimelineEvent[] {
  return activityLog.map(entry => ({
    timestamp: entry.timestamp,
    event_type: entry.category,
    description: `[${entry.action}] ${entry.description}`,
    source: entry.user || "system",
    evidence_ref: undefined,
    artifact_path: entry.file_path || undefined,
  }));
}

function makeActivity(overrides: Partial<ActivityLogEntry> = {}): ActivityLogEntry {
  return {
    id: "act-001",
    timestamp: "2025-01-15T10:00:00Z",
    user: "analyst1",
    category: "file",
    action: "open",
    description: "Opened evidence.E01",
    file_path: "/evidence/evidence.E01",
    details: {},
    ...overrides,
  };
}

describe("Activity Log to Timeline conversion", () => {
  it("converts an activity entry to a timeline event", () => {
    const entries = [makeActivity()];
    const result = activityLogToTimeline(entries);

    expect(result).toHaveLength(1);
    expect(result[0].timestamp).toBe("2025-01-15T10:00:00Z");
    expect(result[0].event_type).toBe("file");
    expect(result[0].description).toBe("[open] Opened evidence.E01");
    expect(result[0].source).toBe("analyst1");
    expect(result[0].artifact_path).toBe("/evidence/evidence.E01");
  });

  it("uses system as source when user is undefined", () => {
    const entries = [makeActivity({ user: undefined })];
    const result = activityLogToTimeline(entries);

    expect(result[0].source).toBe("system");
  });

  it("handles undefined file_path", () => {
    const entries = [makeActivity({ file_path: undefined })];
    const result = activityLogToTimeline(entries);

    expect(result[0].artifact_path).toBeUndefined();
  });

  it("sets evidence_ref to undefined", () => {
    const entries = [makeActivity()];
    const result = activityLogToTimeline(entries);

    expect(result[0].evidence_ref).toBeUndefined();
  });

  it("formats description as [action] description", () => {
    const entries = [makeActivity({ action: "compute", description: "SHA-256 hash" })];
    const result = activityLogToTimeline(entries);

    expect(result[0].description).toBe("[compute] SHA-256 hash");
  });

  it("maps category to event_type", () => {
    const categories: ActivityCategory[] = ["file", "hash", "export", "bookmark", "search", "note"];
    const entries = categories.map((cat, i) =>
      makeActivity({ id: `act-${i}`, category: cat })
    );
    const result = activityLogToTimeline(entries);

    categories.forEach((cat, i) => {
      expect(result[i].event_type).toBe(cat);
    });
  });

  it("converts multiple entries preserving order", () => {
    const entries = [
      makeActivity({ id: "a1", timestamp: "2025-01-15T10:00:00Z", action: "open" }),
      makeActivity({ id: "a2", timestamp: "2025-01-15T11:00:00Z", action: "hash" }),
      makeActivity({ id: "a3", timestamp: "2025-01-15T12:00:00Z", action: "export" }),
    ];
    const result = activityLogToTimeline(entries);

    expect(result).toHaveLength(3);
    expect(result[0].timestamp).toBe("2025-01-15T10:00:00Z");
    expect(result[2].timestamp).toBe("2025-01-15T12:00:00Z");
  });

  it("returns empty array for empty activity log", () => {
    const result = activityLogToTimeline([]);
    expect(result).toEqual([]);
  });
});
