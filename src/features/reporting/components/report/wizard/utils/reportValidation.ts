import type { COCItem, ForensicReport, CustodyRecord } from "../../types";
import { timelineInstant } from "@/features/timeline/timelineOrder";
import { reportAlgorithm } from "./reportHash";

function uniqueIds(label: string, ids: string[]) {
  const seen = new Set<string>();
  for (const id of ids) {
    if (!id?.trim() || id !== id.trim() || /[\p{Cc}]/u.test(id) || seen.has(id)) {
      throw new Error(`Missing, ambiguous or duplicate ${label} identifier.`);
    }
    seen.add(id);
  }
  return seen;
}

function requireInstant(value: string, field: string) {
  if (!timelineInstant(value)) throw new Error(`${field} requires a valid date and time with Z or a UTC offset.`);
}

/** Validate both portable JSON and native output. Do not silently normalize
 * invalid dates or manufacture missing custody contacts. */
export function validateReport(report: ForensicReport, selected: ReadonlySet<string>) {
  const ids = uniqueIds("evidence", report.evidence_items.map(item => item.evidence_id));
  if (ids.size !== selected.size) throw new Error("The evidence selection is stale. Review the source list.");
  uniqueIds("finding", report.findings.map(item => item.id));
  const requireEvidence = (id: string) => {
    if (!ids.has(id)) throw new Error(`Unknown or deselected evidence reference: ${id}`);
  };
  for (const finding of report.findings) {
    finding.evidence_refs.forEach(requireEvidence);
    for (const value of finding.timestamps) requireInstant(value, "Finding timestamp");
  }
  for (const event of report.timeline) {
    if (event.evidence_ref) requireEvidence(event.evidence_ref);
    requireInstant(event.timestamp, "Timeline event");
  }
  for (const hash of report.hash_records) {
    if (hash.timestamp !== undefined) requireInstant(hash.timestamp, "Hash timestamp");
  }
  for (const record of report.chain_of_custody as CustodyRecord[]) {
    requireInstant(record.timestamp, "Custody activity");
    if (!record.action.trim() || !record.handler.trim()) throw new Error("Record the custody action and handler.");
    if (!record.evidence_id) throw new Error("Select the evidence for each custody record.");
    requireEvidence(record.evidence_id);
    if (record.action === "Transferred" || record.released_by || record.received_by) {
      if (!record.evidence_id || !record.released_by?.trim() || !record.received_by?.trim()) {
        throw new Error("A custody transfer requires evidence and both parties.");
      }
    }
  }
  if (report.report_type !== "chain_of_custody") return;
  const items = report.coc_items ?? [];
  if (!items.length) throw new Error("No active custody items to export.");
  uniqueIds("custody item", items.map(item => item.id));
  uniqueIds("custody number", items.map(item => item.coc_number));
  uniqueIds("custody transfer", items.flatMap(item => item.transfers.map(transfer => transfer.id)));
  for (const item of items) {
    if ("source_evidence_id" in item && typeof item.source_evidence_id === "string") {
      requireEvidence(item.source_evidence_id);
    }
    validateCustodyItem(item, report.case_info.case_number);
  }
}

/** Validate before a draft becomes immutable as well as before publication. */
export function validateCustodyItem(item: COCItem, caseNumber: string) {
  uniqueIds("custody item", [item.id]);
  uniqueIds("custody number", [item.coc_number]);
  uniqueIds("custody transfer", item.transfers.map(transfer => transfer.id));
  if (!item.evidence_id.trim() || !item.case_number.trim() || item.case_number !== caseNumber) {
    throw new Error("Each custody item needs an evidence ID and the current case number.");
  }
  if (item.status === "locked") {
    if (!item.locked_at || !item.locked_by?.trim()) {
      throw new Error("A locked custody record is missing its lock details.");
    }
    requireInstant(item.locked_at, "Custody lock");
  }
  for (const hash of item.intake_hashes) reportAlgorithm(hash.algorithm, hash.value);
  for (const transfer of item.transfers) {
    requireInstant(transfer.timestamp, "Custody transfer");
    if (!transfer.released_by.trim() || !transfer.received_by.trim()) {
      throw new Error("A custody transfer requires both parties.");
    }
  }
}
