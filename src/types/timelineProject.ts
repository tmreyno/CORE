// Legacy payload used by timeline, comparison and recovery commands.
// A saved .cffx has a different shape and a numeric version.
export interface TimelineProject {
  name: string;
  path: string;
  created_at: string;
  modified_at: string;
  version: string;
  bookmarks: unknown[];
  notes: unknown[];
  activity_log: unknown[];
  evidence_items: unknown[];
  metadata: Record<string, unknown>;
}
