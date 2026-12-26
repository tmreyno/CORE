import type { ProjectBookmark } from "../../../../types/project";
import type { Finding } from "../../types";

export function bookmarkFinding(bookmark: ProjectBookmark): Finding {
  return {
    id: `finding-bm-${bookmark.id}`,
    title: bookmark.name,
    severity: "Informational",
    category: bookmark.tags?.find(t=>t!=="Reviewed") || "Bookmark",
    description: bookmark.notes?.trim() || `Bookmarked: ${bookmark.name}`,
    artifact_paths: [bookmark.target_path],
    timestamps: [bookmark.created_at],
    evidence_refs: [],
    analysis: "",
  };
}
