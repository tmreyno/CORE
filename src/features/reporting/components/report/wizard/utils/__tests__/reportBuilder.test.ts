// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { describe, it, expect, vi } from "vitest";
import { getPreference } from "@/features/settings/components/preferences";
import { nativeReport } from "../nativeReport";
import { reportAlgorithm } from "../reportHash";
import { reportTimeline } from "../reportTimeline";
import { validateReport } from "../reportValidation";
import { prefillCocFromContainer, overlayCocFromCollection } from "../cocPrefill";
import type { ActivityLogEntry } from "@/types/project";
import type { ContainerInfo } from "@/types";
import { buildForensicReport } from "../reportBuilder";
import { groupEvidenceFiles, reportErrors } from "../evidenceUtils";
import type { ReportBuilderParams } from "../reportBuilder";
import type { TimelineEvent } from "../../../types";
import type { ProjectDbReportEvidence } from "../../../../../api/report";

// Mock preferences
vi.mock("@/features/settings/components/preferences", () => ({
  getPreference: vi.fn(() => true),
}));

function makeAccessor<T>(value: T) {
  return () => value;
}

function makeMinimalParams(
  overrides: Partial<ReportBuilderParams> = {},
): ReportBuilderParams {
  return {
    metadata: makeAccessor({
      title: "Test Report",
      report_number: "FR-2025-0001",
      version: "1.0",
      classification: "Internal" as const,
      generated_at: "2025-01-15T10:00:00Z",
      generated_by: "FFX",
    }),
    caseInfo: makeAccessor({ case_number: "CASE-001" }),
    examiner: makeAccessor({ name: "Test Examiner", certifications: [] }),
    executiveSummary: makeAccessor(""),
    scope: makeAccessor(""),
    methodology: makeAccessor(""),
    conclusions: makeAccessor(""),
    findings: makeAccessor([]),
    chainOfCustody: makeAccessor([]),
    groupedEvidence: makeAccessor([]),
    selectedEvidence: makeAccessor(new Set<string>()),
    appendicesEnabled: true,
    examinerSignature: makeAccessor(""),
    examinerSignedDate: makeAccessor(""),
    supervisorName: makeAccessor(""),
    supervisorSignature: makeAccessor(""),
    supervisorSignedDate: makeAccessor(""),
    digitalSignatureConfirmed: makeAccessor(false),
    approvalNotes: makeAccessor(""),
    fileInfoMap: new Map(),
    fileHashMap: new Map(),
    ...overrides,
  };
}

describe("buildForensicReport", () => {
  it("excludes saved digests until the evidence has been rechecked", () => {
    const file = { path: "/case/image.ad1", filename: "image.ad1", container_type: "AD1", size: 1024 };
    const hashes = new Map([[file.path, {
      algorithm: "MD5", hash: "c".repeat(32), verified: null as boolean | null, fromProjectCache: true,
    }]]);
    const params = makeMinimalParams({
      groupedEvidence: () => groupEvidenceFiles([file]),
      selectedEvidence: () => new Set([file.path]),
      fileHashMap: hashes,
    });
    const reopened = buildForensicReport(params);
    expect(reopened.hash_records).toEqual([]);
    expect(reopened.evidence_items[0].acquisition_hashes).toEqual([]);
    expect(reopened.evidence_items[0].notes).toContain("Saved hash excluded");
    hashes.set(file.path, { algorithm: "MD5", hash: "d".repeat(32), verified: true, fromProjectCache: false });
    expect(buildForensicReport(params).hash_records).toEqual([
      expect.objectContaining({ value: "d".repeat(32), verified: true }),
    ]);
  });

  it("retains FTK omissions and drops a cached match after a segment disappears", () => {
    const file = {
      path: "/case/volume.ad1", filename: "volume.ad1", size: 1024,
      container_type: "AD1", segment_count: 16,
    };
    const missing: string[] = [];
    const params = makeMinimalParams({
      groupedEvidence: () => groupEvidenceFiles([file]),
      selectedEvidence: () => new Set([file.path]),
      fileInfoMap: new Map([[file.path, {
        ad1: {
          segment: { segment_number: 16 }, missing_segments: missing,
          companion_log: {
            omitted_count: 1, omitted_examples: ["System Volume Information"], logged_segments: 1,
          },
        },
      }]]) as ReportBuilderParams["fileInfoMap"],
      fileHashMap: new Map([[file.path, {
        algorithm: "MD5", hash: "c".repeat(32), verified: true, computedAt: "2026-01-01T00:00:00Z",
      }]]),
    });
    const complete = buildForensicReport(params);
    expect(complete.hash_records[0].verified).toBe(true);
    expect(complete.evidence_items[0].notes).toContain("System Volume Information");
    expect(complete.evidence_items[0].notes).toContain("1 original segment");
    missing.push(".ad10");
    const incomplete = buildForensicReport(params);
    expect(incomplete.hash_records).toEqual([]);
    expect(incomplete.evidence_items[0].capacity).toBeUndefined();
    expect(incomplete.evidence_items[0].notes).toContain("Missing segments: .ad10");
    missing.pop();
    params.fileStatusMap = new Map([[file.path, { status: "error", error: "Damaged block" }]]);
    expect(buildForensicReport(params).hash_records).toEqual([]);
  });

  it("keeps same-name images separate and reports a failed read without a digest", () => {
    const disk = {
      path: "/case/image.E01", filename: "image.E01", container_type: "E01",
      segment_count: 4, total_segment_size: 840000000, size: 840000000,
    };
    const logical = {
      path: "/case/image.ad1", filename: "image.ad1", container_type: "AD1",
      segment_count: 5, total_segment_size: 1074000000, size: 1074000000,
    };
    const report = buildForensicReport(makeMinimalParams({
      groupedEvidence: () => groupEvidenceFiles([disk, logical]),
      selectedEvidence: () => new Set([disk.path, logical.path]),
      fileStatusMap: new Map([
        [disk.path, { status: "error", error: "Missing segment 3" }],
        [logical.path, { status: "error", error: "Hash mismatch" }],
      ]),
      fileHashMap: new Map([[logical.path, {
        algorithm: "MD5", hash: "b".repeat(32), verified: false, computedAt: "2026-01-01T00:00:00Z",
      }]]),
    }));
    expect(report.evidence_items).toHaveLength(2);
    expect(report.evidence_items).toEqual(expect.arrayContaining([
      expect.objectContaining({
        description: disk.filename, capacity: undefined,
        notes: expect.stringContaining("4 segments. Evidence warning — Missing segment 3"),
      }),
      expect.objectContaining({ description: logical.filename, notes: expect.stringContaining("5 segments. Evidence warning — Hash mismatch") }),
    ]));
    expect(report.hash_records).toEqual([
      expect.objectContaining({ item_reference: logical.path, verified: false }),
    ]);
  });

  it("keeps EWF storage bytes out of capacity and carries metadata errors through a retry", () => {
    const file = { path: "/case/pc.E01", filename: "pc.E01", container_type: "EnCase (E01)",
      size: 5677756470, segment_count: 3, total_segment_size: 5677756470 };
    const error = "Incomplete EWF image: missing segment 2 after segment 1";
    const rows = new Map([[file.path, { status: "error", error }]]);
    const verification = new Map<string, { status: string; error: string }>();
    const params = makeMinimalParams({
      groupedEvidence: () => groupEvidenceFiles([file]),
      selectedEvidence: () => new Set([file.path]),
      fileStatusMap: reportErrors(verification, rows),
      fileHashMap: new Map([[file.path, { algorithm: "MD5", hash: "c".repeat(32), verified: true }]]),
    });
    const partial = buildForensicReport(params);
    expect(partial.evidence_items[0].capacity).toBeUndefined();
    expect(partial.evidence_items[0].notes).toContain(error);
    expect(partial.hash_records).toEqual([]);
    rows.set(file.path, { status: "loaded", error: "" });
    verification.set(file.path, { status: "error", error: "Read failed" });
    expect(reportErrors(verification, rows).get(file.path)?.error).toBe("Read failed");
    verification.clear();
    params.fileStatusMap = reportErrors(verification, rows);
    params.fileInfoMap.set(file.path, { container: file.path, e01: {
      format_version: "EWF1", segment_count: 4, sector_count: 41943040, bytes_per_sector: 512,
      total_size: 21474836480, chunk_count: 655360, sectors_per_chunk: 64, compression: "Good (Fast)",
    } });
    const restored = buildForensicReport(params);
    expect(restored.evidence_items[0].capacity).toBe("21474836480");
    expect(restored.evidence_items[0].notes).toContain("4 segments");
    expect(restored.hash_records[0].verified).toBe(true);
  });

  it("reports only selected hashes and preserves unknown verification", () => {
    const file = { path: "/case/disk.E01", filename: "disk.E01", size: 52, container_type: "E01" };
    const digest = { algorithm: "MD5", hash: "a".repeat(32), verified: null, computedAt: "2025-01-15T10:00:00Z" };
    const report = buildForensicReport(makeMinimalParams({
      groupedEvidence: () => [{ primaryFile: file, segments: [file], segmentCount: 1, totalSize: 52, baseName: "disk" }],
      selectedEvidence: () => new Set([file.path]),
      fileHashMap: new Map([[file.path, digest], ["/case/other.ad1", digest]]),
    }));
    expect(report.hash_records).toEqual([{
      item_reference: file.path, timestamp: digest.computedAt, source_id: "EV001",
      source_ref: { evidence_id: "EV001", container_path: file.path }, algorithm: "MD5", value: digest.hash, verified: undefined,
    }]);
  });
  describe("basic report generation", () => {
    it("generates a report with required fields", () => {
      const report = buildForensicReport(makeMinimalParams());
      expect(report.metadata.title).toBe("Test Report");
      expect(report.case_info.case_number).toBe("CASE-001");
      expect(report.examiner.name).toBe("Test Examiner");
    });

    it("includes tools info", () => {
      const report = buildForensicReport(makeMinimalParams());
      expect(report.tools).toHaveLength(1);
      expect(report.tools[0].name).toBe("CORE-FFX");
    });
  });

  describe("timeline from project activity log", () => {
    it("returns empty timeline when no projectTimeline provided", () => {
      const report = buildForensicReport(makeMinimalParams());
      expect(report.timeline).toEqual([]);
    });

    it("returns empty timeline when projectTimeline accessor returns empty", () => {
      const report = buildForensicReport(
        makeMinimalParams({
          projectTimeline: makeAccessor([]),
        }),
      );
      expect(report.timeline).toEqual([]);
    });

    it("includes timeline events from projectTimeline", () => {
      const events: TimelineEvent[] = [
        {
          timestamp: "2025-01-15T10:00:00Z",
          event_type: "file",
          description: "[open] Opened evidence.E01",
          source: "analyst1",
          artifact_path: "/evidence/evidence.E01",
        },
        {
          timestamp: "2025-01-15T11:00:00Z",
          event_type: "hash",
          description: "[compute] Computed SHA-256",
          source: "analyst1",
        },
      ];

      const report = buildForensicReport(
        makeMinimalParams({
          projectTimeline: makeAccessor(events),
        }),
      );

      expect(report.timeline).toHaveLength(2);
      expect(report.timeline[0].event_type).toBe("file");
      expect(report.timeline[0].description).toBe("[open] Opened evidence.E01");
      expect(report.timeline[0].source).toBe("analyst1");
      expect(report.timeline[0].artifact_path).toBe("/evidence/evidence.E01");
      expect(report.timeline[1].event_type).toBe("hash");
    });

    it("preserves all timeline event fields", () => {
      const event: TimelineEvent = {
        timestamp: "2025-03-01T09:00:00Z",
        event_type: "export",
        description: "[generate] Generated report",
        source: "examiner",
        evidence_ref: "EV001",
        artifact_path: "/output/report.pdf",
      };

      const report = buildForensicReport(
        makeMinimalParams({
          projectTimeline: makeAccessor([event]),
        }),
      );

      expect(report.timeline[0]).toEqual(event);
    });
  });

  describe("chain of custody passthrough", () => {
    it("includes chain of custody records", () => {
      const custody = [
        {
          timestamp: "2025-01-10T08:00:00Z",
          action: "Examination session",
          handler: "analyst1",
          location: "Lab-PC",
          notes: "Duration: 45 min (1.0.0)",
        },
      ];

      const report = buildForensicReport(
        makeMinimalParams({
          chainOfCustody: makeAccessor(custody),
        }),
      );

      expect(report.chain_of_custody).toHaveLength(1);
      expect(report.chain_of_custody[0].action).toBe("Examination session");
      expect(report.chain_of_custody[0].handler).toBe("analyst1");
    });
  });

  describe("project DB engine appendices", () => {
    const image = { path: "/case/logical.ad1", filename: "logical.ad1", container_type: "AD1", size: 1024 };
    const fullReport = () => {
      const projectDbEvidence: ProjectDbReportEvidence = {
        evidenceItems: [],
        hashRecords: [
          {
            item: "logical.ad1",
            source_id: "ad1:/case/logical.ad1:/docs/a.txt",
            source_ref: {
              kind: "ad1",
              container_path: "/case/logical.ad1",
              entry_path: "/docs/a.txt",
            },
            algorithm: "SHA256",
            value: "abcdef1234567890",
            computed_at: "2026-02-16T10:02:00Z",
            verified: true,
          },
        ],
        hashAlgorithmSummaries: [
          {
            algorithm: "SHA256",
            algorithmLabel: "SHA-256",
            count: 1,
            evidenceFileCount: 1,
            sourceCount: 1,
            latestComputedAt: null,
          },
        ],
        verificationResultSummaries: [],
        artifacts: [],
        artifactSummaries: [],
        artifactCategories: [],
        artifactEvidenceSummaries: [],
        artifactExtractorSummaries: [],
        sourceAnalyses: [],
        sourceAnalysisSummaries: [
          {
            id: "analysis-1",
            sourceId: "ad1:/case/logical.ad1:/docs/a.txt",
            totalSize: 42,
            totalSizeDisplay: "42 bytes",
            offset: 0,
            bytesAnalyzed: 42,
            bytesAnalyzedDisplay: "42 bytes",
            magicHex: "25 50 44 46",
            signatureCount: 1,
            primarySignature: "PDF Document",
            primaryMimeType: "application/pdf",
            primaryCategory: "document",
            entropy: 4.25,
            printableRatio: 0.75,
            isLikelyText: true,
            indicators: [],
            indicatorCount: 0,
            analyzedAt: "2026-02-16T10:03:00Z",
            analyzer: "core-source-analysis",
          },
        ],
        sourceAnalysisCategorySummaries: [
          {
            category: "document",
            count: 1,
            evidenceFileCount: 1,
            avgEntropy: 4.25,
            textLikeCount: 1,
            latestAnalyzedAt: "2026-02-16T10:03:00Z",
          },
        ],
        annotations: [
          {
            id: "ann-1",
            filePath: "ad1:/case/logical.ad1:/docs/a.txt",
            containerPath: "/case/logical.ad1",
            annotationType: "hex-magic",
            offsetStart: 0,
            offsetEnd: 16,
            lineStart: null,
            lineEnd: null,
            label: "Magic Bytes",
            content: "Initial signature bytes: 25 50 44 46",
            color: "#38bdf8",
            createdBy: "hex-viewer",
            createdAt: "2026-02-16T10:04:00Z",
            modifiedAt: "2026-02-16T10:04:00Z",
          },
        ],
      };

      return makeMinimalParams({
        groupedEvidence: () => groupEvidenceFiles([image]),
        selectedEvidence: () => new Set([image.path]),
        fileHashMap: new Map([[image.path, { algorithm: "MD5", hash: "d".repeat(32), verified: true }]]),
        projectDbEvidence: makeAccessor(projectDbEvidence),
      });
    };

    it("keeps project DB appendices for a full report with current hashes", () => {
      const report = buildForensicReport(fullReport());
      expect(report.appendices.length).toBe(3);
      expect(report.appendices[0].title).toBe(
        "Project Hash and Verification Summary",
      );
      expect(report.appendices[0].content).toContain("Hash Records");
      expect(report.appendices[0].content).toContain(
        "ad1:/case/logical.ad1:/docs/a.txt",
      );
      expect(report.appendices[0].content).toContain("abcdef1234567890");
      expect(report.appendices[1].title).toBe("Source Analysis Summary");
      expect(report.appendices[1].content).toContain("PDF Document");
      expect(report.appendices[2].title).toBe(
        "Hex Review and Annotation Findings",
      );
      expect(report.appendices[2].content).toContain("hex-magic");
    });
    it("omits every project appendix for partial, empty or stale selections", () => {
      const files = [image, ...["lean.ad1", "third.ad1"].map(filename => ({
        ...image, filename, path: "/case/" + filename,
      }))];
      const parameters = fullReport();
      parameters.groupedEvidence = () => groupEvidenceFiles(files);
      for (const paths of [[files[1].path], [], [image.path, files[1].path, "/case/missing.ad1"]]) {
        parameters.selectedEvidence = () => new Set(paths);
        const report = buildForensicReport(parameters);
        expect(report.appendices).toEqual([]);
        expect(JSON.stringify(report)).not.toContain("abcdef1234567890");
        expect(report.evidence_items.map(item => item.description)).toEqual(
          files.filter(file => paths.includes(file.path)).map(file => file.filename),
        );
      }
      expect(buildForensicReport({ ...parameters, groupedEvidence: () => [], selectedEvidence: () => new Set() }).appendices).toEqual([]);
    });
    it("honors the Appendices toggle even when all evidence is selected", () => {
      expect(buildForensicReport({ ...fullReport(), appendicesEnabled: false }).appendices).toEqual([]);
    });
    it("keeps historical hashes out when only saved digests are available", () => {
      const parameters = fullReport();
      parameters.fileHashMap.get(image.path)!.fromProjectCache = true;
      const report = buildForensicReport(parameters);
      expect(report.appendices.map(item => item.title)).toEqual([
        "Source Analysis Summary", "Hex Review and Annotation Findings",
      ]);
      expect(JSON.stringify(report)).not.toContain("abcdef1234567890");
    });
  });

  describe("signatures", () => {
    it("includes examiner signature when provided", () => {
      const report = buildForensicReport(
        makeMinimalParams({
          examinerSignature: makeAccessor("John Doe"),
          examinerSignedDate: makeAccessor("2025-01-15"),
          digitalSignatureConfirmed: makeAccessor(true),
        }),
      );

      expect(report.signatures).toBeDefined();
      expect(report.signatures).toHaveLength(1);
      expect(report.signatures![0].role).toBe("examiner");
      expect(report.signatures![0].certified).toBe(true);
    });

    it("omits signatures when none provided", () => {
      const report = buildForensicReport(makeMinimalParams());
      expect(report.signatures).toBeUndefined();
    });
  });
});

describe("evidence, comparison and custody attribution", () => {
  const files = ["/a/disk.E01", "/a/disk.E02", "/b/disk.E01", "/b/disk.E02"].map(path => ({
    path, filename: path.slice(3), container_type: "E01", size: 100,
  }));
  const groups = groupEvidenceFiles(files);
  const selected = new Set([files[2].path]);
  const path = files[2].path;
  const computedAt = "2026-04-01T10:50:03.123456-08:00";
  const digest = {
    algorithm: "SHA-256", hash: "a".repeat(64), verified: false, computedAt,
    verifiedAgainst: "b".repeat(64), comparisonSource: "stored" as const,
  };
  const info = { e01: { evidence_number: "Tag 12", examiner_name: "Acquirer",
    acquiry_date: "2024-9-01 4:19:10", description: "Acquisition",
    stored_hashes: [{ algorithm: "unrecognized", hash: "aabb" }], total_size: 85899345920,
  }} as unknown as ContainerInfo;
  const params = () => makeMinimalParams({
    groupedEvidence: () => groups, selectedEvidence: () => selected,
    fileHashMap: new Map([[path, digest]]), fileInfoMap: new Map([[path, info]]),
  });

  it("keeps the case qualification and both EWF references while verification is pending", () => {
    const input = params();
    input.caseInfo = () => ({ case_number: "CASE-001", description: "Pending review.\nNo handoff asserted." });
    input.fileHashMap.clear();
    input.fileStatusMap = new Map([[path, { status: "hashing" }]]);
    input.fileInfoMap.set(path, { e01: { ...info.e01, stored_hashes: [
      { algorithm: "MD5", hash: "e".repeat(32), verified: true, timestamp: computedAt },
      { algorithm: "SHA-1", hash: "f".repeat(40), verified: false },
    ] } } as ContainerInfo);
    const report = buildForensicReport(input);
    validateReport(report, selected);
    const wire = JSON.parse(JSON.stringify(nativeReport(report)));
    expect(wire.case_info.description).toBe(input.caseInfo().description);
    expect(wire.executive_summary).toBeUndefined();
    expect(wire.hash_records).toEqual([]);
    expect(wire.chain_of_custody).toEqual([]);
    expect(wire.evidence_items[0].verification_hashes).toEqual([]);
    expect(wire.evidence_items[0].notes).toContain("No computed hash available");
    const refs = wire.evidence_items[0].acquisition_hashes;
    expect(refs).toMatchObject([
      { algorithm: "MD5", value: "e".repeat(32) },
      { algorithm: "SHA1", value: "f".repeat(40) },
    ]);
    for (const ref of refs) {
      expect(ref).toMatchObject({ item: path, source_id: "EV002", source_ref: { evidence_id: "EV002" } });
      expect(ref).not.toHaveProperty("verified");
      expect(ref).not.toHaveProperty("computed_at");
    }
    vi.mocked(getPreference).mockReturnValueOnce(false);
    expect(buildForensicReport(input).evidence_items[0].acquisition_hashes).toEqual([]);
    input.unavailable = [files[3].path];
    expect(buildForensicReport(input).evidence_items[0].acquisition_hashes).toEqual([]);
  });

  it("deduplicates identical stored comparisons and flags conflicting or malformed headers", () => {
    const input = params();
    input.fileInfoMap.set(path, { e01: { ...info.e01, stored_hashes: [
      { algorithm: "SHA256", hash: digest.verifiedAgainst.toUpperCase() },
      { algorithm: "SHA256", hash: "c".repeat(64) },
      { algorithm: "MD5", hash: "truncated" },
    ] } } as ContainerInfo);
    const item = buildForensicReport(input).evidence_items[0];
    expect(item.acquisition_hashes.map(h => h.value)).toEqual([digest.verifiedAgainst, "c".repeat(64)]);
    expect(item.verification_hashes).toMatchObject([{ value: digest.hash, verified: false }]);
    expect(item.notes).toContain("Conflicting stored references");
    expect(item.notes).toContain("Invalid or unsupported EWF hash references omitted: 1");
    input.fileStatusMap = new Map([[path, { status: "error", error: "Hash mismatch" }]]);
    const mismatch = buildForensicReport(input).evidence_items[0];
    expect(mismatch.acquisition_hashes).toEqual(item.acquisition_hashes);
    expect(mismatch.notes).toContain("Conflicting stored references");
    input.fileStatusMap = new Map([[path, { status: "error", error: "Read failed" }]]);
    expect(buildForensicReport(input).evidence_items[0].acquisition_hashes).toEqual([]);
  });

  it("binds a second-segment finding and event to the selected source, preserving IDs and instants", () => {
    const input = params();
    input.findings = () => files.map((file, index) => ({
      id: "finding-bm-" + index, title: "Deleted file", severity: "High" as const, category: "DeletedData",
      description: "Partial recovery only", timestamps: [computedAt], artifact_paths: [file.path + "::/item.txt"],
      analysis: "Truncated", evidence_refs: [],
    }));
    input.projectTimeline = () => reportTimeline(files.map((file): ActivityLogEntry => ({
      id: file.path, user: "Examiner", description: "Read", timestamp: computedAt,
      file_path: file.path, category: "file", action: "open",
    })), groups, selected, true);
    input.chainOfCustody = () => [{ timestamp: computedAt, handler: "AA", action: "Analyzed", source_path: path }];
    const report = buildForensicReport(input);
    validateReport(report, selected);
    const native = nativeReport(report);
    expect(native.findings.map(f => f.finding_id)).toEqual(["finding-bm-2", "finding-bm-3"]);
    expect(native.findings[1]).toMatchObject({
      description: "Partial recovery only", related_files: ["/b/disk.E02::/item.txt"],
      supporting_evidence: ["EV002"], notes: "Truncated",
    });
    expect(native.timeline.map(event => event.evidence_id)).toEqual(["EV002", "EV002"]);
    expect(native.chain_of_custody[0]).toMatchObject({
      evidence_id: "EV002", purpose: "Activity only — Analyzed — AA", released_by: "", received_by: "",
    });
    expect(native.evidence_items?.[0]).not.toHaveProperty("acquisition_date");
    expect(native.evidence_items?.[0].notes).toContain("2024-9-01 4:19:10");
    expect(report.evidence_items[0].acquisition_hashes[0].value).toBe(digest.verifiedAgainst);
    expect(report.evidence_items[0].verification_hashes[0]).toMatchObject({ value: digest.hash, verified: false, computed_at: computedAt });
    expect(report.hash_records[0]).toMatchObject({
      item_reference: path, source_id: "EV002", timestamp: computedAt, verified: false,
      source_ref: { evidence_id: "EV002", comparison_source: "stored", expected_hash: digest.verifiedAgainst },
    });
    expect(JSON.stringify(report)).not.toContain("/a/disk");
  });

  it("rejects contradictory timeline links and dangling finding references", () => {
    const input = params();
    input.findings = () => [{
      id: "f", title: "Finding", category: "Other", severity: "Low", description: "test",
      timestamps: [], evidence_refs: ["EV999"], artifact_paths: [], analysis: "",
    }];
    expect(() => validateReport(buildForensicReport(input), selected)).toThrow(/Unknown/);
    expect(() => reportTimeline([{
      id: "conflict", user: "Examiner", description: "Read", category: "file", action: "open",
      timestamp: computedAt, file_path: files[0].path, details: { containerPath: path },
    }], groups, selected, true)).toThrow(/Conflicting/);
  });

  it("checks all digest widths using the native writer algorithm names", () => {
    const lengths = { MD5: 32, SHA1: 40, SHA256: 64, SHA512: 128, Blake2b: 128, Blake3: 64, XXH3: 32, XXH64: 16 };
    for (const [algorithm, width] of Object.entries(lengths)) {
      expect(reportAlgorithm(algorithm, "F".repeat(width))).toBe(algorithm);
      expect(() => reportAlgorithm(algorithm, "F".repeat(width - 1))).toThrow();
      expect(() => reportAlgorithm(algorithm, "z".repeat(width))).toThrow();
    }
  });

  it("does not promote a history match to verified acquisition", () => {
    const input = params();
    input.fileHashMap.set(path, { ...digest, verified: true, verifiedAgainst: digest.hash, comparisonSource: "history" });
    const report = buildForensicReport(input);
    expect(report.hash_records[0].verified).toBeUndefined();
    expect(report.evidence_items[0].acquisition_hashes).toEqual([]);
    expect(report.evidence_items[0].notes).toContain("Matches prior computation only");
  });

  it("suppresses cached results after a failed or offline secondary segment or an explicit gap", () => {
    const input = params();
    input.fileStatusMap = new Map([[files[3].path, { status: "error" }]]);
    expect(buildForensicReport(input).hash_records).toEqual([]);
    input.fileStatusMap = undefined;
    input.unavailable = [files[3].path];
    expect(buildForensicReport(input).hash_records).toEqual([]);
    input.unavailable = [];
    input.groupedEvidence = () => groupEvidenceFiles([files[2], { ...files[3], filename: "disk.E03", path: "/b/disk.E03" }]);
    expect(buildForensicReport(input).hash_records).toEqual([]);
  });

  it("rejects conflicting comparisons, invalid algorithms, duplicate IDs and impossible dates", () => {
    const input = params();
    input.fileHashMap.set(path, { ...digest, verified: true });
    expect(() => buildForensicReport(input)).toThrow(/Conflicting/);
    input.fileHashMap.set(path, { ...digest, algorithm: "unknown" });
    expect(() => buildForensicReport(input)).toThrow(/unsupported/);
    const report = buildForensicReport(params());
    report.evidence_items.push(report.evidence_items[0]);
    expect(() => validateReport(report, selected)).toThrow(/duplicate/);
    report.evidence_items.pop();
    report.timeline.push({ timestamp: "2025-02-29T12:00:00Z", event_type: "event", source: path, description: "" });
    expect(() => validateReport(report, selected)).toThrow(/Timeline event/);
  });

  it("keeps header and collection facts separate from custody and intake", () => {
    const item = prefillCocFromContainer(groups[1], info, "CASE-001", "Reviewer");
    expect(item).toMatchObject({
      source: path, acquisition_date: "2024-9-01 4:19:10", evidence_id: "Tag 12", item_type: "ForensicImage",
      capacity: "80.0 GiB", submitted_by: "", received_by: "", entered_custody_date: "", condition: "", intake_hashes: [],
    });
    expect(item.notes).toContain("Container examiner: Acquirer");
    expect(item.notes).toContain("unrecognized");
    expect(item.collected_date).toBeUndefined();
    const updated = overlayCocFromCollection(item, {
      collection_date: "2024-08-31", collecting_officer: "Collector",
    } as Parameters<typeof overlayCocFromCollection>[1]);
    expect(updated).toMatchObject({ collected_date: "2024-08-31", submitted_by: "", entered_custody_date: "" });
  });
});
