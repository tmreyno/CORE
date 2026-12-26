import type { ActivityLogEntry } from "@/types/project";
import { orderTimeline } from "@/features/timeline/timelineOrder";
import type { ActivityFilter, SortDirection } from "./types";

export interface FilterOptions {
  filter: ActivityFilter;
  sortDirection: SortDirection;
  searchQuery: string;
  dateFrom: string;
  dateTo: string;
}

/** The panel and its filtered exports share the same ordered selection. */
export function applyFilters(entries: readonly ActivityLogEntry[], opts: FilterOptions) {
  const query = opts.searchQuery.toLowerCase().trim();
  const selected = entries.filter(entry => {
    if (opts.filter !== "all" && entry.category !== opts.filter) return false;
    return !query || [entry.description, entry.action, entry.user, entry.file_path]
      .some(value => value?.toLowerCase().includes(query));
  });
  return orderTimeline(selected, {
    newestFirst: opts.sortDirection === "newest",
    dateFrom: opts.dateFrom,
    dateTo: opts.dateTo,
  }).events;
}
