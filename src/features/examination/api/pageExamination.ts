import { invoke } from "@/infrastructure/tauri/invoke";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree/types";

export interface PageDocument {
  id: string;
  pageCount: number;
}

export interface PageProgress {
  id: string;
  first: number;
  last: number;
  current: number;
  processed: number;
  skipped: number;
  failed: number;
  cancelled: boolean;
  running: boolean;
  error: string | null;
}

export interface PageReport {
  cache: {
    recognized: number;
    empty: number;
    failed: number;
    sampled: number;
    matches: number;
    hits: Array<{ page: number; status: string }>;
  };
  job: PageProgress | null;
}

export interface PageText {
  text: string;
  status: string;
}

export const pageExamination = {
  open: ({ containerPath, entryPath, size, dataAddr, itemAddr }: SelectedEntry) =>
    invoke<PageDocument>("pdf_page_open", {
      source: { containerPath, entryPath, size, dataAddr, itemAddr },
    }),
  status: (id: string, query: string, offset: number) =>
    invoke<PageReport>("pdf_page_status", { id, query, offset }),
  text: (id: string, page: number) => invoke<PageText | null>("pdf_page_text", { id, page }),
  recognize: (id: string, first: number, last: number, redo: boolean) =>
    invoke<void>("pdf_page_recognize", { id, first, last, redo }),
  cancel: (id: string) => invoke<void>("pdf_page_cancel", { id }),
};
