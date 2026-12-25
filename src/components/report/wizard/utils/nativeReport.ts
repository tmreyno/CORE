import type { ForensicReport } from "../../types";

const categories = new Set([
  "UserActivity", "FileSystem", "InternetHistory", "Communication", "Documents",
  "Media", "DeletedData", "AntiForensics", "Malware", "SystemEvents", "NetworkActivity",
  "ExternalDevices", "Encryption", "Timeline", "Other",
]);

// The portable report schema differs from the native renderer. Adapt only at
// the IPC boundary so editable findings and exported JSON keep their original IDs.
export function nativeReport(report: Pick<ForensicReport, "findings" | "timeline" | "chain_of_custody" | "appendices">) {
  return {
    ...report,
    appendices: report.appendices.map(appendix => appendix.content_type === "Markdown"
      ? { ...appendix, content_type: "Text", content: readableAppendix(appendix.content) }
      : appendix),
    findings: report.findings.map((finding, index) => {
      const knownCategory = categories.has(finding.category);
      return {
        finding_id: `F${String(index + 1).padStart(3, "0")}`,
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
    chain_of_custody: report.chain_of_custody.map(record => ({
      ...record,
      // A session handler does not establish a transfer of custody.
      purpose: [record.action, record.handler].filter(Boolean).join(" — "),
    })),
  };
}

// Project database appendices use Markdown tables. The native rich-text
// renderers support paragraphs and lists, but have no Markdown table parser.
function readableAppendix(content: string) {
  const lines = content.split(/\r?\n/);
  const out: string[] = [];
  const cells = (line: string) => line.trim().slice(1, -1).split(/(?<!\\)\|/).map(cell => cell.trim().split("\\|").join("|"));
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
