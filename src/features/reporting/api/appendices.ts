// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import type { ProjectDbAnnotationRecord } from "@/api/commands";
import type { ProjectDbReportAppendix, ProjectDbReportEvidence } from "./contracts";
import { artifactMetadataSummary } from "./artifactMetadata";
import { buildSystemIdentityReportMarkdown } from "@/utils/systemIdentitySummary";

/**
 * Convert project DB engine facts into report appendices accepted by the
 * ForensicReport renderers.
 */
export function buildProjectDbEvidenceAppendices(
  evidence: ProjectDbReportEvidence,
  startIndex = 0,
): ProjectDbReportAppendix[] {
  const appendices: ProjectDbReportAppendix[] = [];

  const hashContent = buildHashAppendix(evidence);
  if (hashContent) {
    appendices.push(
      makeAppendix(
        startIndex + appendices.length,
        "Project Hash and Verification Summary",
        hashContent,
      ),
    );
  }

  const artifactContent = buildArtifactAppendix(evidence);
  if (artifactContent) {
    appendices.push(
      makeAppendix(
        startIndex + appendices.length,
        "Normalized Artifact Summary",
        artifactContent,
      ),
    );
  }

  const identityRecords = (evidence.systemIdentityArtifacts ?? evidence.artifacts)
    .filter((record) => record.category === "systeminfo");
  const identityTotal = evidence.artifactCategories.find((row) => row.category === "systeminfo")?.count ?? 0;
  const systemIdentityContent = [
    identityTotal > identityRecords.length
      ? `Partial identity report. Showing ${identityRecords.length} of ${identityTotal} identity artifacts. ${identityTotal - identityRecords.length} omitted due to the report limit.`
      : "",
    buildSystemIdentityReportMarkdown(identityRecords),
  ].filter(Boolean).join("\n\n");
  if (systemIdentityContent) {
    appendices.push(
      makeAppendix(
        startIndex + appendices.length,
        "System Identity Summary",
        systemIdentityContent,
      ),
    );
  }

  const sourceAnalysisContent = buildSourceAnalysisAppendix(evidence);
  if (sourceAnalysisContent) {
    appendices.push(
      makeAppendix(
        startIndex + appendices.length,
        "Source Analysis Summary",
        sourceAnalysisContent,
      ),
    );
  }

  const annotationContent = buildAnnotationAppendix(evidence);
  if (annotationContent) {
    appendices.push(
      makeAppendix(
        startIndex + appendices.length,
        "Hex Review and Annotation Findings",
        annotationContent,
      ),
    );
  }

  return appendices;
}

function makeAppendix(
  index: number,
  title: string,
  content: string,
): ProjectDbReportAppendix {
  return {
    appendix_id: String.fromCharCode("A".charCodeAt(0) + index),
    title,
    content_type: "Markdown",
    content,
  };
}

function buildHashAppendix(evidence: ProjectDbReportEvidence): string {
  const lines: string[] = [];

  // Imported references without a recorded time use the Unix epoch in the project cache.
  const hashTime = (time?: string | null) =>
    time && Date.parse(time) !== 0 ? time : "Not recorded";

  if (evidence.hashAlgorithmSummaries.length > 0) {
    lines.push("### Hash Algorithms");
    lines.push("");
    lines.push(
      "| Algorithm | Hashes | Evidence Files | Sources | Latest Computed |",
    );
    lines.push("| --- | ---: | ---: | ---: | --- |");
    for (const summary of evidence.hashAlgorithmSummaries) {
      lines.push(
        appendixRow`| ${summary.algorithmLabel || summary.algorithm} | ${summary.count} | ${summary.evidenceFileCount} | ${summary.sourceCount} | ${hashTime(summary.latestComputedAt)} |`,
      );
    }
    lines.push("");
  }

  if (evidence.verificationResultSummaries.length > 0) {
    lines.push("### Verification Results");
    lines.push("");
    lines.push("| Result | Checks | Hashes | Latest Verified |");
    lines.push("| --- | ---: | ---: | --- |");
    for (const summary of evidence.verificationResultSummaries) {
      lines.push(
        appendixRow`| ${summary.result} | ${summary.count} | ${summary.hashCount} | ${summary.latestVerifiedAt || "-"} |`,
      );
    }
    lines.push("");
  }

  if (evidence.hashRecords.length > 0) {
    lines.push("### Hash Records");
    lines.push("");
    lines.push("| Item | Source | Algorithm | Hash Value | Computed At | Verified |");
    lines.push("| --- | --- | --- | --- | --- | --- |");
    for (const record of evidence.hashRecords.slice(0, 250)) {
      lines.push(
        appendixRow`| ${record.item || "-"} | ${record.source_id || "-"} | ${record.algorithm} | \`${record.value}\` | ${hashTime(record.computed_at)} | ${record.verified == null ? "Not recorded" : record.verified ? "Match" : "Mismatch"} |`,
      );
    }
    if (evidence.hashRecords.length > 250) {
      lines.push(
        `| ... | ... | ... | ... | ... | ${evidence.hashRecords.length - 250} more records omitted |`,
      );
    }
    lines.push("");
  }

  return lines.join("\n").trim();
}

function buildArtifactAppendix(evidence: ProjectDbReportEvidence): string {
  const lines: string[] = [];

  const total = evidence.artifactCategories.reduce((sum, row) => sum + row.count, 0);
  if (total > evidence.artifactSummaries.length) {
    lines.push(
      `Artifact details include ${evidence.artifactSummaries.length} of ${total} records. ${total - evidence.artifactSummaries.length} omitted due to the report limit. Category counts cover all records.`,
      "",
    );
  }

  if (evidence.artifactCategories.length > 0) {
    lines.push("### Artifact Categories");
    lines.push("");
    lines.push("| Category | Count |");
    lines.push("| --- | ---: |");
    for (const summary of evidence.artifactCategories) {
      lines.push(appendixRow`| ${summary.category} | ${summary.count} |`);
    }
    lines.push("");
  }

  if (evidence.artifactExtractorSummaries.length > 0) {
    lines.push("### Extractor Coverage");
    lines.push("");
    lines.push(
      "| Extractor | Artifacts | Total Size | Text | Categories | Evidence Files | Latest Extracted |",
    );
    lines.push("| --- | ---: | ---: | ---: | ---: | ---: | --- |");
    for (const summary of evidence.artifactExtractorSummaries) {
      lines.push(
        appendixRow`| ${summary.extractor} | ${summary.count} | ${summary.totalSizeDisplay} | ${summary.textCount} | ${summary.categoryCount} | ${summary.evidenceFileCount} | ${summary.latestExtractedAt || "-"} |`,
      );
    }
    lines.push("");
  }

  if (evidence.artifactSummaries.length > 0) {
    lines.push("### Extracted Artifacts");
    lines.push("");
    lines.push(
      "| Name | Category | Type | Size | Key Metadata | Source | Extractor |",
    );
    lines.push("| --- | --- | --- | ---: | --- | --- | --- |");
    for (const artifact of evidence.artifactSummaries.slice(0, 250)) {
      lines.push(
        appendixRow`| ${artifact.name} | ${artifact.category} | ${artifact.typeDescription} | ${artifact.sizeDisplay} | ${artifactMetadataSummary(artifact.metadata)} | ${artifact.sourceId} | ${artifact.extractor} |`,
      );
    }
    if (evidence.artifactSummaries.length > 250) {
      lines.push(
        `| ... | ... | ... | ... | ... | ${evidence.artifactSummaries.length - 250} additional artifact(s) omitted from appendix preview | ... |`,
      );
    }
    lines.push("");
  }

  return lines.join("\n").trim();
}

// A filename or parsed field must stay in its own row and column.
function appendixRow(parts: TemplateStringsArray, ...values: unknown[]): string {
  return values.reduce<string>((row, value, i) => {
    const cell = String(value ?? "-")
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/\|/g, "&#124;").replace(/\r\n?|\n/g, "&#10;");
    return row + cell + parts[i + 1];
  }, parts[0]);
}

function buildSourceAnalysisAppendix(
  evidence: ProjectDbReportEvidence,
): string {
  const lines: string[] = [];

  if (evidence.sourceAnalysisCategorySummaries.length > 0) {
    lines.push("### Source Analysis Categories");
    lines.push("");
    lines.push(
      "| Category | Analyses | Evidence Files | Average Entropy | Text-like | Latest Analyzed |",
    );
    lines.push("| --- | ---: | ---: | ---: | ---: | --- |");
    for (const summary of evidence.sourceAnalysisCategorySummaries) {
      lines.push(
        appendixRow`| ${summary.category} | ${summary.count} | ${summary.evidenceFileCount} | ${summary.avgEntropy.toFixed(3)} | ${summary.textLikeCount} | ${summary.latestAnalyzedAt || "-"} |`,
      );
    }
    lines.push("");
  }

  if (evidence.sourceAnalysisSummaries.length > 0) {
    lines.push("### Source Analysis Records");
    lines.push("");
    lines.push(
      "| Source | Category | Signature | Bytes Analyzed | Entropy | Printable Ratio | Text-like | Analyzer |",
    );
    lines.push("| --- | --- | --- | ---: | ---: | ---: | --- | --- |");
    for (const summary of evidence.sourceAnalysisSummaries.slice(0, 250)) {
      lines.push(
        appendixRow`| ${summary.sourceId} | ${summary.primaryCategory} | ${summary.primarySignature || "-"} | ${summary.bytesAnalyzedDisplay} | ${summary.entropy.toFixed(3)} | ${(summary.printableRatio * 100).toFixed(1)}% | ${summary.isLikelyText ? "yes" : "no"} | ${summary.analyzer} |`,
      );
    }
    if (evidence.sourceAnalysisSummaries.length > 250) {
      lines.push(
        `| ... | ... | ... | ... | ... | ... | ... | ${evidence.sourceAnalysisSummaries.length - 250} additional analysis record(s) omitted from appendix preview |`,
      );
    }
    lines.push("");
  }

  const indicatorRows = evidence.sourceAnalysisSummaries
    .flatMap((summary) =>
      (summary.indicators ?? []).slice(0, 20).map((indicator) => ({
        sourceId: summary.sourceId,
        ...indicator,
      })),
    )
    .slice(0, 250);
  if (indicatorRows.length > 0) {
    lines.push("### Extracted Source Indicators");
    lines.push("");
    lines.push("| Source | Type | Value | Offset | Confidence |");
    lines.push("| --- | --- | --- | ---: | --- |");
    for (const indicator of indicatorRows) {
      lines.push(
        appendixRow`| ${indicator.sourceId} | ${indicator.indicatorType} | ${indicator.value} | 0x${indicator.offset.toString(16).toUpperCase()} | ${indicator.confidence} |`,
      );
    }
    lines.push("");
  }

  return lines.join("\n").trim();
}

function buildAnnotationAppendix(evidence: ProjectDbReportEvidence): string {
  const lines: string[] = [];
  const annotations = evidence.annotations ?? [];

  if (annotations.length === 0) return "";

  lines.push("### Offset and Review Annotations");
  lines.push("");
  if (annotations.slice(0, 250).some(row => row.annotationType === "hex-embedded-signature")) {
    lines.push("An embedded signature marks a byte pattern. Its confidence describes the pattern match. Confirm the file structure separately before identifying an embedded file.");
    lines.push("");
  }
  lines.push(
    "| Source | Type | Range | Label | Finding | Created By | Created At |",
  );
  lines.push("| --- | --- | --- | --- | --- | --- | --- |");
  for (const annotation of annotations.slice(0, 250)) {
    lines.push(
      appendixRow`| ${annotation.filePath} | ${annotation.annotationType} | ${annotationRange(annotation)} | ${annotation.label} | ${annotation.content || "-"} | ${annotation.createdBy} | ${annotation.createdAt} |`,
    );
  }
  if (annotations.length > 250) {
    lines.push(
      `| ... | ... | ... | ... | ${annotations.length - 250} additional annotation(s) omitted from appendix preview | ... | ... |`,
    );
  }
  lines.push("");

  return lines.join("\n").trim();
}

function annotationRange(annotation: ProjectDbAnnotationRecord): string {
  if (typeof annotation.offsetStart === "number") {
    const start = `0x${annotation.offsetStart.toString(16).toUpperCase()}`;
    const end =
      typeof annotation.offsetEnd === "number"
        ? `0x${annotation.offsetEnd.toString(16).toUpperCase()}`
        : "";
    return end ? `${start}-${end}` : start;
  }

  if (typeof annotation.lineStart === "number") {
    const end =
      typeof annotation.lineEnd === "number" ? `-${annotation.lineEnd}` : "";
    return `line ${annotation.lineStart}${end}`;
  }

  return "-";
}
