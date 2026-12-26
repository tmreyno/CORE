import { invoke } from "@/infrastructure/tauri/invoke";

export interface SegmentInventory {
  expected: number | null;
  available: number;
  issues: string[];
  parts: { number: number; path: string; size: number | null; issue: string | null }[];
  fingerprint: string;
}

/** Inspect segment headers and sizes without reading the entire image. */
export function evidenceSegmentInventory({ path }: { path: string }) {
  return invoke<SegmentInventory>("evidence_segment_inventory", { path });
}
