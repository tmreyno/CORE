import type { ActivityLogEntry } from "../../../../types/project";
import { orderTimeline } from "../../../../utils/timelineOrder";
import type { TimelineEvent } from "../../types";
import { hasFullEvidenceSelection, reportSources } from "./evidenceUtils";
import type { EvidenceGroup } from "../types";

export function reportTimeline(
  events: readonly ActivityLogEntry[],
  groups: readonly EvidenceGroup[],
  selected: ReadonlySet<string>,
  enabled: boolean,
): TimelineEvent[] {
  if (!enabled) return [];
  const complete = hasFullEvidenceSelection(groups, selected);
  const sourceFor = reportSources(groups);
  const ids = new Set([...selected].map(sourceFor).filter(Boolean));
  // Retain case-wide activity only for complete reports. A path embedded in
  // an event must not override a contradictory explicit container.
  const scoped = events.flatMap(entry => {
    const container = entry.details?.containerPath;
    const pathId = entry.file_path ? sourceFor(entry.file_path) : undefined;
    const id = typeof container === "string" && container ? sourceFor(container) : pathId;
    if (pathId && pathId !== id) throw new Error("Conflicting timeline evidence references.");
    if (!complete && (!id || !ids.has(id))) return [];
    return [{ ...entry, evidence_ref: id }];
  });
  return orderTimeline(scoped).events.map(entry => ({
    timestamp: entry.timestamp,
    event_type: entry.category,
    description: `[${entry.action}] ${entry.description}`,
    source: entry.user || "Unattributed",
    artifact_path: entry.file_path || undefined,
    evidence_ref: entry.evidence_ref,
  }));
}
