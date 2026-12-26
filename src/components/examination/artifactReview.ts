import type { ArtifactRecord } from "../../api/artifactExamination";
import type { ExaminationFinding } from "./types";

export type RecordOrder = "newest" | "oldest" | "name" | "source";

export function filterText(query?: string) {
  const text = query?.trim() ?? "";
  if (/^coverage:/i.test(text)) return "";
  return text.replace(/^content:/i, "").replace(/^"(.+)"$/, "$1").trim();
}

export function timestampIndex(row: ArtifactRecord, label: string) {
  return label ? row.times.findIndex(([name]) => name === label) : 0;
}

export function visibleRecords(rows: ArtifactRecord[], filter: string, order: RecordOrder, label: string) {
  const needle = filter.trim().toLowerCase();
  const matches = (text: string) => text.toLowerCase().includes(needle);
  const result = rows.filter(row => !needle || matches(row.title) || matches(row.summary) ||
    row.fields.some(([key, value]) => matches(key) || matches(value)) ||
    row.times.some(([key, value]) => matches(key) || matches(value)));
  if (order === "source") return result;
  if (order === "name") return result.sort((a, b) => a.title.localeCompare(b.title));
  const stamp = (row: ArtifactRecord) => row.times[timestampIndex(row, label)]?.[1];
  // The backend emits a fixed number of fractional digits in UTC. Lexical
  // comparison preserves the order of two events in the same millisecond.
  return result.sort((a, b) => {
    const left = stamp(a);
    const right = stamp(b);
    if (left === right) return 0;
    if (!left) return 1;
    if (!right) return -1;
    return (left < right ? -1 : 1) * (order === "newest" ? -1 : 1);
  });
}

export function artifactFinding(row: ArtifactRecord, timeIndex: number, filter = ""): ExaminationFinding {
  const time = row.times[timeIndex];
  // Retain the timestamp role in both the saved finding and its locator.
  const id = timeIndex > 0 && time ? `${row.id}@${timeIndex}` : row.id;
  // A hit may be in a late field (e.g. EventData). Keep enough context to
  // recognize the match when the saved finding appears in the report.
  const needle = filter.trim().toLowerCase();
  const fields = [...row.fields];
  const match = needle ? fields.findIndex(([key,value])=>value.toLowerCase().includes(needle)||key.toLowerCase().includes(needle)) : -1;
  if (match > 0) fields.unshift(...fields.splice(match,1));
  const lines = [row.summary, time && `${time[0]} · ${time[1]}`,
    ...fields.slice(0, 6).map(([key, value]) => {
      const start = Math.max(0,value.toLowerCase().indexOf(needle)-100);
      return `${key} · ${start ? "…" : ""}${value.slice(start,start+350)}${value.length>start+350 ? "…" : ""}`;
    })];
  // Timeline rows display the bookmark title, so carry the role there too.
  // In particular a target modification must not look like a link launch.
  const title = time ? `${time[0]} · ${row.title}` : row.title;
  return { kind: "artifact", id, title, description: lines.filter(Boolean).join("\n"), timestamp: time?.[1] };
}
