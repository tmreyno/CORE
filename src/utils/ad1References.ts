import type { Ad1Info, ContainerInfo } from "../types/containerInfo";
import { algorithmsMatch } from "../types/hash";

/** The generic and AD1 readers can expose the same FTK companion twice.
 * Prefer the generic record with its verification date. Keep conflicts visible. */
export function additionalAd1References(info?: ContainerInfo | null) {
  const log = info?.ad1?.companion_log;
  if (!log) return [];
  const generic = info?.companion_log?.stored_hashes ?? [];
  return [
    ["MD5", log.md5_hash],
    ["SHA-1", log.sha1_hash],
    ["SHA-256", log.sha256_hash],
  ].flatMap(([algorithm, hash]) => {
    if (!algorithm || !hash || generic.some(ref =>
      algorithmsMatch(ref.algorithm, algorithm) && ref.hash.toLowerCase() === hash.toLowerCase()
    )) return [];
    // An acquisition date does not establish when this digest was recorded.
    return [{ algorithm, hash, timestamp: null }];
  });
}

/** Image verification cannot attest to items FTK never collected. */
export function ad1AcquisitionWarnings(info?: Ad1Info | null): string[] {
  const log = info?.companion_log;
  if (!log) return [];
  const warnings: string[] = [];
  if (log.omitted_count) {
    const names = log.omitted_examples?.join(", ");
    const items = log.omitted_count === 1 ? "item" : "items";
    warnings.push(`FTK could not acquire ${log.omitted_count} ${items}${names ? ` (${names})` : ""}. Verification covers only the acquired data.`);
  }
  const count = info?.segment?.segment_number;
  if (count && log.logged_segments && count !== log.logged_segments) {
    const logged = log.logged_segments;
    warnings.push(`The FTK log lists ${logged} original segment${logged === 1 ? "" : "s"}. This image declares ${count}. Check the segment history before relying on the log.`);
  }
  return warnings;
}
