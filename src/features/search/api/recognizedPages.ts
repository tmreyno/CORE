import { invoke } from "@/infrastructure/tauri/invoke";

export interface PageHit {
  containerPath: string;
  path: string;
  size: number;
  itemAddr?: number | null;
  dataAddr?: number | null;
  page: number;
  excerpt: string;
}

export function searchRecognizedPages({ term, sources, offset }: {
  term: string;
  sources: string[];
  offset: number;
}) {
  return invoke<PageHit[]>("search_recognized_pages", { term, sources, offset });
}
