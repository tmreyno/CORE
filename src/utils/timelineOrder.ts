/** The raw project timestamp stays on the record for display and export. */
export function timelineInstant(value: string) {
  // An explicit offset is essential during a daylight-saving fold. Do not let
  // the examiner's local zone fill in missing offsets or Date round fractions.
  const parts = /^(\d{4}-\d{2}-\d{2})[Tt ](\d{2}:\d{2}:\d{2})(?:\.(\d+))?([Zz]|[+-]\d{2}:\d{2})$/.exec(value);
  if (!parts) return null;
  const [, day, time, digits = "", offset] = parts;
  const wall = `${day}T${time}`;
  const date = new Date(`${wall}Z`);
  // Some engines silently carry impossible dates or 24:00 into the next day.
  if (!Number.isFinite(date.getTime()) || date.toISOString().slice(0, 19) !== wall) return null;
  let minutes = 0;
  if (offset.length > 1) {
    const h = Number(offset.slice(1, 3));
    const m = Number(offset.slice(4));
    if (h > 23 || m > 59) return null;
    minutes = (h * 60 + m) * (offset[0] === "-" ? -1 : 1);
  }
  // Lexical comparison of decimal fractions is exact once trailing zeros
  // have been removed. No floating-point Unix timestamp is needed.
  let end = digits.length;
  while (end && digits[end - 1] === "0") end--;
  return { second: date.getTime() / 1000 - minutes * 60, fraction: digits.slice(0, end) };
}

interface TimelineOptions {
  newestFirst?: boolean;
  /** Inclusive local calendar days from the examiner's date inputs. */
  dateFrom?: string;
  dateTo?: string;
}

/** Stable ties retain every record. Keep unresolved timestamps in input order
 * after the dated rows and out of the reported time bounds. */
export function orderTimeline<T extends { timestamp: string }>(
  input: readonly T[],
  { newestFirst = false, dateFrom, dateTo }: TimelineOptions = {},
) {
  const dated: { row: T; second: number; fraction: string }[] = [];
  const unresolved: T[] = [];
  const from = dateFrom ? Number(dateFrom.replace(/-/g, "")) : -Infinity;
  const to = dateTo ? Number(dateTo.replace(/-/g, "")) : Infinity;
  for (const row of input) {
    const key = timelineInstant(row.timestamp);
    if (!key) {
      if (!dateFrom && !dateTo) unresolved.push(row);
      continue;
    }
    if (dateFrom || dateTo) {
      // Date-only strings parsed as UTC shift the selected day west of UTC.
      // Comparing local calendar fields also handles 23- and 25-hour days.
      const local = new Date(key.second * 1000);
      const day = local.getFullYear() * 10000 + (local.getMonth() + 1) * 100 + local.getDate();
      if (!(from <= day && day <= to)) continue;
    }
    dated.push({ row, ...key });
  }
  const direction = newestFirst ? -1 : 1;
  dated.sort((a, b) => direction * (a.second - b.second ||
    (a.fraction < b.fraction ? -1 : a.fraction > b.fraction ? 1 : 0)));
  const last = dated.length - 1;
  const dateRange: [string, string] | null = dated.length
    ? [dated[newestFirst ? last : 0].row.timestamp, dated[newestFirst ? 0 : last].row.timestamp]
    : null;
  return {
    events: dated.map(item => item.row).concat(unresolved),
    dateRange,
    invalidCount: unresolved.length,
  };
}
