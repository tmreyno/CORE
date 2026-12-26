import { invoke } from "@/infrastructure/tauri/invoke";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree/types";

/** Times are normalized UTC strings. Do not round FILETIME ticks via Date. */
export interface ArtifactRecord {
  id: string;
  title: string;
  summary: string;
  fields: [label: string, value: string][];
  times: [label: string, timestamp: string][];
  truncated: boolean;
}

export interface ArtifactView {
  format: string;
  records: ArtifactRecord[];
  notes: string[];
  skipped: number;
  truncated: boolean;
}

const browserStores = new Set([
  "history", "history.db", "cookies", "cookies.sqlite", "places.sqlite", "web data",
  "favicons", "formhistory.sqlite",
]);

// A .db suffix alone does not prove SQLite. Offer records alongside the
// original viewer and let the native reader validate the file header.
export function isGenericDatabase(name: string): boolean {
  const leaf = name.split(/[\\/]/).pop()?.toLowerCase() ?? "";
  return /\.(db|sqlite|sqlite3)$/.test(leaf) && !browserStores.has(leaf);
}
export function isArtifactName(name: string): boolean {
  const leaf = name.split(/[\\/]/).pop()?.toLowerCase() ?? "";
  return /\.(evtx|pf|lnk|automaticdestinations-ms|customdestinations-ms)$/.test(leaf)
    || browserStores.has(leaf) || isGenericDatabase(leaf);
}

export function examineArtifact(entry: SelectedEntry): Promise<ArtifactView> {
  return invoke<ArtifactView>("examine_artifact", {
    containerPath: entry.containerPath,
    entryPath: entry.entryPath,
    dataAddr: entry.dataAddr ?? null,
    size: entry.size,
  });
}
