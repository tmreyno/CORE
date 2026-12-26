import type { ProjectBookmark } from "../../../../types/project";
import type { Finding } from "../../types";

export function bookmarkFinding(bookmark: ProjectBookmark): Finding {
  const { searchQuery, coverage, matchType } = bookmark.context ?? {};
  const query = typeof searchQuery === "string" ? searchQuery.trim() : "";
  const detail = bookmark.context?.examination as
    | { id?: unknown; timestamp?: unknown }
    | undefined;
  const time =
    typeof detail?.timestamp === "string" &&
    Number.isFinite(Date.parse(detail.timestamp))
      ? detail.timestamp
      : undefined;
  const description = [bookmark.notes?.trim()];
  if (typeof detail?.id === "string")
    description.push(`Source record ${detail.id}.`);
  if (time) description.push(`Evidence time ${time}.`);
  if (query) {
    description.push(`Saved from the search “${query}”.`);
    if (matchType === "content") {
      if (coverage === "ocr")
        description.push(
          "OCR text matched. Check the original for transcription errors.",
        );
      if (coverage === "mail")
        description.push(
          "The search matched indexed text from the email store.",
        );
      if (coverage === "forensic")
        description.push(
          "The search matched text extracted from the forensic artifact.",
        );
      if (coverage === "legacy")
        description.push(
          "The search matched text extracted from the Office document.",
        );
    }
  }
  return {
    id: `finding-bm-${bookmark.id}`,
    title: bookmark.name,
    severity: "Informational",
    category: bookmark.tags?.find((t) => t !== "Reviewed") || "Bookmark",
    description:
      description.filter(Boolean).join(" ") || `Bookmarked: ${bookmark.name}`,
    artifact_paths: [bookmark.target_path],
    timestamps: [time ?? bookmark.created_at],
    evidence_refs: [],
    analysis: "",
  };
}
