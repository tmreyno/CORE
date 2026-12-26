import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree/types";

export interface ExaminationFinding {
  id: string;
  title: string;
  description: string;
  timestamp?: string;
  kind: "message" | "artifact" | "page";
}

export interface ExaminationProps {
  entry: SelectedEntry;
  initialId?: string;
  query?: string;
  projectPath?: string;
  onBookmark: (item: ExaminationFinding) => void;
  onTimeline?: (item: ExaminationFinding) => void;
}
