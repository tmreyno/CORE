import type { ActivityLogEntry } from "../../../../types/project";
import type { TimelineEvent } from "../../types";
import { hasFullEvidenceSelection } from "./evidenceUtils";
import type { EvidenceGroup } from "../types";

export function reportTimeline(
  events: readonly ActivityLogEntry[],
  groups: readonly EvidenceGroup[],
  selected: ReadonlySet<string>,
  enabled: boolean,
): TimelineEvent[] {
  if (!enabled) return [];
  const complete = hasFullEvidenceSelection(groups, selected);
  const paths = new Set<string>();
  for (const group of groups) {
    if (!selected.has(group.primaryFile.path)) continue;
    paths.add(group.primaryFile.path);
    for (const segment of group.segments) paths.add(segment.path);
  }
  // A partial report must not silently include project-wide history. Match
  // whole source paths, including entries logged by older versions of CORE.
  return events.filter(entry => {
    if (complete) return true;
    const source = entry.details?.containerPath;
    if (typeof source === "string") return paths.has(source);
    const path = entry.file_path;
    return !!path && (paths.has(path) || paths.has(path.split("::", 1)[0]));
  }).map(entry => ({
    timestamp: entry.timestamp,
    event_type: entry.category,
    description: `[${entry.action}] ${entry.description}`,
    source: entry.user || "system",
    artifact_path: entry.file_path || undefined,
  }));
}
