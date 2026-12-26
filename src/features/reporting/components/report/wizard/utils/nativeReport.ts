import type { CustodyRecord, ForensicReport } from "../../types";

const categories = new Set([
  "UserActivity", "FileSystem", "InternetHistory", "Communication", "Documents",
  "Media", "DeletedData", "AntiForensics", "Malware", "SystemEvents", "NetworkActivity",
  "ExternalDevices", "Encryption", "Timeline", "Other",
]);

// The portable report schema differs from the native renderer. Adapt only at
// the IPC boundary so editable findings and exported JSON keep their original IDs.
export function nativeReport(report: Pick<ForensicReport, "findings" | "timeline" | "chain_of_custody" | "appendices"> & Partial<Pick<ForensicReport, "evidence_items" | "coc_items">>) {
  return {
    ...report,
    // Preserve acquisition metadata without inventing a receipt or timezone.
    evidence_items: report.evidence_items?.map(({ acquisition_date, ...item }) => ({
      ...item,
      notes: [item.notes, acquisition_date && `Acquisition time (as recorded): ${acquisition_date}`]
        .filter(Boolean).join("\n") || undefined,
    })),
    coc_items: report.coc_items?.map(item => ({
      ...item,
      intake_hashes: item.intake_hashes.map(({ item, computed_at, ...hash }) => ({
        ...hash, item_reference: item, timestamp: computed_at,
      })),
    })),
    appendices: report.appendices.map(appendix => appendix.content_type === "Markdown"
      ? { ...appendix, content_type: "Text", content: readableAppendix(appendix.content) }
      : appendix),
    findings: report.findings.map(finding => {
      const knownCategory = categories.has(finding.category);
      return {
        finding_id: finding.id,
        title: finding.title,
        description: finding.description,
        severity: finding.severity === "Informational" ? "Info" : finding.severity,
        category: knownCategory ? finding.category : "Other",
        related_files: finding.artifact_paths,
        supporting_evidence: finding.evidence_refs,
        timestamps: finding.timestamps,
        exhibits: [],
        notes: [
          !knownCategory && finding.category && `Category: ${finding.category}`,
          finding.analysis, finding.conclusions,
        ].filter(Boolean).join("\n") || undefined,
      };
    }),
    timeline: report.timeline.map(event => ({
      ...event, timestamp_type: event.event_type, artifact: event.artifact_path, evidence_id: event.evidence_ref,
    })),
    chain_of_custody: report.chain_of_custody.map((record: CustodyRecord) => ({
      ...record,
      // A session handler does not establish a transfer of custody.
      released_by: record.released_by || "",
      received_by: record.received_by || "",
      purpose: [
        !(record.released_by && record.received_by) && "Activity only",
        record.action, record.handler,
      ].filter(Boolean).join(" — "),
    })),
  };
}

// Project database appendices use Markdown tables. The native rich-text
// renderers support paragraphs and lists, but have no Markdown table parser.
function readableAppendix(content: string) {
  const lines = content.split(/\r?\n/);
  const out: string[] = [];
  // Decode only the entities written by appendixRow, after splitting the
  // columns. A literal "&lt;" from evidence must remain literal.
  const entities: Record<string, string> = {
    "&amp;": "&", "&lt;": "<", "&gt;": ">", "&#124;": "|", "&#10;": "\n",
  };
  const cells = (line: string) => line.trim().slice(1, -1).split(/(?<!\\)\|/).map(cell =>
    cell.trim().split("\\|").join("|").replace(/&(?:amp|lt|gt|#124|#10);/g, code => entities[code]),
  );
  const row = (line: string) => /^\s*\|.*\|\s*$/.test(line);
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (row(line) && row(lines[i + 1] ?? "") && cells(lines[i + 1]).every(cell => /^:?-+:?$/.test(cell))) {
      const headings = cells(line);
      i++;
      while (row(lines[i + 1] ?? "")) {
        const values = cells(lines[++i]);
        out.push(values.map((value, j) => `${headings[j] ?? "Value"}: ${value}`).join(" · "), "");
      }
    } else {
      out.push(line.replace(/^#{1,6}\s+/, ""));
    }
  }
  return out.join("\n").trim();
}
