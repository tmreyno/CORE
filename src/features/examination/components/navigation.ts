import { timelineInstant } from "@/features/timeline/timelineOrder";
import { isArtifactName } from "../api/artifactExamination";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree/types";
import type { ProjectBookmark, ActivityLogEntry } from "@/types/project";
import type { ExaminationFinding } from "./types";

export function examinerFor(entry: SelectedEntry) {
  if (entry.isDir || entry.isDiskFile) return;
  if (isArtifactName(entry.name)) return "artifact";
  if (/\.(?:ost|pst|msg|eml|mbox)$/i.test(entry.name)) return "message";
  if (/\.pdf$/i.test(entry.name)) return "page";
}

// Only a literal search can be forwarded as an in-document term. Never
// present a filename, coverage group or Boolean expression as a text match.
export function examinationTerm(raw: string) {
  const value = raw
    .trim()
    .replace(
      /^(?:coverage:(?:mail|ocr|legacy|forensic)|extension:[\w-]+)\s+AND\s+/i,
      "",
    )
    .replace(
      /\s+AND\s+(?:coverage:(?:mail|ocr|legacy|forensic)|extension:[\w-]+)$/i,
      "",
    );
  const term = value.match(/(?:^|\s)content:(".*?"|[^\s]+)/i)?.[1] ?? value;
  if (/^".*"$/.test(term)) return term.slice(1, -1);
  return /\b(?:AND|OR|NOT)\b|^\w+:|[()*?]/i.test(term) ? "" : term;
}

export type ExaminationFocus = ReturnType<typeof savedFocus>;

export function savedFocus(context?: Record<string, unknown>) {
  const item = context?.examination as Partial<ExaminationFinding> | undefined;
  return {
    initialId: typeof item?.id === "string" ? item.id : undefined,
    query:
      typeof context?.searchQuery === "string"
        ? context.searchQuery
        : undefined,
    coverage:
      typeof context?.coverage === "string" ? context.coverage : undefined,
  };
}

// Evidence timestamps describe events on the source. Keep the actual
// investigator audit log unchanged and derive these rows on display/export.
export function evidenceEvents(
  bookmarks: readonly ProjectBookmark[] = [],
): ActivityLogEntry[] {
  return bookmarks.flatMap((bookmark) => {
    const context = bookmark.context;
    const item = context?.examination as ExaminationFinding | undefined;
    const entry = context?.entry as SelectedEntry | undefined;
    if (
      context?.timeline !== true ||
      !entry?.containerPath ||
      typeof item?.timestamp !== "string" ||
      !timelineInstant(item.timestamp)
    )
      return [];
    return [
      {
        id: "source-event:" + bookmark.id,
        timestamp: item.timestamp,
        category: "file" as const,
        action: "evidence_event",
        user: "Evidence",
        description: bookmark.name,
        file_path: bookmark.target_path,
        details: {
          bookmarkId: bookmark.id,
          containerPath: entry.containerPath,
          recordId: item.id,
        },
      },
    ];
  });
}
