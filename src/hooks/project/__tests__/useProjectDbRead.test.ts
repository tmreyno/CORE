// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { beforeEach, describe, expect, it, vi } from "vitest";
import { mockInvoke } from "../../../__tests__/setup";
import type { FFXProject } from "../../../types/project";
import type { ProjectDbStats } from "../../../types/projectDb";

const dbSyncMocks = vi.hoisted(() => ({
  batchUpsertEvidenceFiles: vi.fn(),
  insertHashAsync: vi.fn(),
  insertVerification: vi.fn(),
  upsertCaseDocument: vi.fn(),
  upsertBookmark: vi.fn(),
  upsertNote: vi.fn(),
  insertActivity: vi.fn(),
  upsertTag: vi.fn(),
  upsertUser: vi.fn(),
  upsertSession: vi.fn(),
  upsertSavedSearch: vi.fn(),
  insertReport: vi.fn(),
}));

vi.mock("../useProjectDbSync", () => ({
  dbSync: dbSyncMocks,
}));

import { restoreSessionClosures, seedDatabaseFromProject } from "../useProjectDbRead";

function makeStats(overrides: Partial<ProjectDbStats> = {}): ProjectDbStats {
  return {
    totalActivities: 0,
    totalSessions: 0,
    totalUsers: 0,
    totalEvidenceFiles: 0,
    totalHashes: 0,
    totalVerifications: 0,
    totalBookmarks: 0,
    totalNotes: 0,
    totalTags: 0,
    totalReports: 0,
    totalSavedSearches: 0,
    totalCaseDocuments: 0,
    totalProcessedDatabases: 0,
    totalAxiomCases: 0,
    totalArtifactCategories: 0,
    totalExports: 0,
    totalCustodyRecords: 0,
    totalClassifications: 0,
    totalExtractions: 0,
    totalViewerHistory: 0,
    totalAnnotations: 0,
    totalRelationships: 0,
    totalCocItems: 0,
    totalCocTransfers: 0,
    totalEvidenceCollections: 0,
    totalCollectedItems: 0,
    dbSizeBytes: 0,
    walExists: false,
    walSizeBytes: 0,
    schemaVersion: 1,
    ...overrides,
  };
}

describe("seedDatabaseFromProject", () => {
  beforeEach(() => {
    for (const mock of Object.values(dbSyncMocks)) {
      mock.mockReset();
    }
    dbSyncMocks.batchUpsertEvidenceFiles.mockResolvedValue(1);
  });

  it("restores cached documents and seeds hashes against existing evidence IDs", async () => {
    const existingEvidencePath = "/case/evidence.E01";
    const legacyOnlyPath = "/case/legacy.AD1";
    const project = {
      evidence_cache: {
        discovered_files: [
          {
            path: existingEvidencePath,
            filename: "evidence.E01",
            container_type: "E01",
            size: 1024,
            segment_count: 1,
          },
        ],
        computed_hashes: {
          [existingEvidencePath]: {
            algorithm: "SHA-256",
            hash: "a".repeat(64),
            verified: true,
            verified_against: "a".repeat(64),
            computed_at: "2026-02-16T10:00:00Z",
          },
        },
        cached_at: "2026-02-16T10:00:00Z",
      },
      hash_history: {
        files: {
          [legacyOnlyPath]: [
            {
              algorithm: "SHA-1",
              hash_value: "b".repeat(40),
              computed_at: "2026-02-16T10:01:00Z",
              verification: {
                result: "match",
                verified_against: "b".repeat(40),
                verified_at: "2026-02-16T10:02:00Z",
              },
            },
          ],
        },
      },
      case_documents_cache: {
        documents: [
          {
            path: "/case/docs/COC.pdf",
            filename: "COC.pdf",
            size: 4096,
            format: "PDF",
            document_type: "chain_of_custody",
            case_number: "CASE-001",
            evidence_id: "EV-001",
            modified: "2026-02-16T09:00:00Z",
          },
        ],
      },
    } as unknown as FFXProject;

    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "project_db_get_stats") {
        return Promise.resolve(makeStats({ totalEvidenceFiles: 1 }));
      }
      if (cmd === "project_db_get_evidence_files") {
        return Promise.resolve([
          {
            id: "existing-db-id",
            path: existingEvidencePath,
            filename: "evidence.E01",
            containerType: "E01",
            totalSize: 1024,
            segmentCount: 1,
            discoveredAt: "2026-02-16T09:00:00Z",
          },
        ]);
      }
      return Promise.reject(new Error(`unexpected command: ${cmd}`));
    });

    await seedDatabaseFromProject(project);

    expect(dbSyncMocks.upsertCaseDocument).toHaveBeenCalledWith(
      project.case_documents_cache!.documents[0],
    );
    expect(dbSyncMocks.batchUpsertEvidenceFiles).toHaveBeenCalledWith([
      expect.objectContaining({
        id: legacyOnlyPath,
        path: legacyOnlyPath,
        filename: "legacy.AD1",
        containerType: "File",
      }),
    ]);
    expect(dbSyncMocks.insertHashAsync).toHaveBeenCalledTimes(2);
    expect(dbSyncMocks.insertHashAsync).toHaveBeenCalledWith(
      expect.objectContaining({
        fileId: "existing-db-id",
        sourceId: existingEvidencePath,
        algorithm: "SHA-256",
        hashValue: "a".repeat(64),
      }),
    );
    expect(dbSyncMocks.insertHashAsync).toHaveBeenCalledWith(
      expect.objectContaining({
        fileId: legacyOnlyPath,
        sourceId: legacyOnlyPath,
        algorithm: "SHA-1",
        hashValue: "b".repeat(40),
      }),
    );
    expect(dbSyncMocks.insertVerification).toHaveBeenCalledTimes(2);
  });
  it("keeps explicit history comparisons when a cached digest is repeated", async () => {
    const digest = "a".repeat(64);
    const at = "2026-02-16T10:00:00Z";
    const row = (time: string, result: string, expected: string) => ({
      algorithm: "SHA256", hash_value: digest, computed_at: at,
      verification: { result, verified_against: expected, verified_at: time },
    });
    const project = {
      evidence_cache: { computed_hashes: {
        image: { algorithm: "SHA-256", hash: digest.toUpperCase(), computed_at: at,
          verified: true, verified_against: digest, comparison_source: "stored" },
      } },
      hash_history: { files: { image: [
        row("2026-02-16T10:00:01Z", "match", digest),
        row("2026-02-16T10:00:02Z", "mismatch", "b".repeat(64)),
        row("2026-02-16T10:00:03Z", "pending", digest),
        row("2026-02-16T10:00:04Z", "match", "b".repeat(64)),
        row("2026-02-16T10:00:05Z", "mismatch", digest),
        row("2026-02-16T10:00:06", "match", digest),
        row("", "match", digest),
      ] } },
    } as unknown as FFXProject;
    mockInvoke.mockResolvedValue(makeStats());
    await seedDatabaseFromProject(project);
    expect(dbSyncMocks.insertHashAsync).toHaveBeenCalledTimes(1);
    const hash = dbSyncMocks.insertHashAsync.mock.calls[0][0];
    expect(hash.algorithm).toBe("SHA-256");
    expect(dbSyncMocks.insertVerification.mock.calls.map(([v]) => v)).toEqual([
      expect.objectContaining({ hashId: hash.id, result: "match", verifiedAt: "2026-02-16T10:00:01Z" }),
      expect.objectContaining({ hashId: hash.id, result: "mismatch", verifiedAt: "2026-02-16T10:00:02Z" }),
    ]);
  });

  it("preserves different references verified at one time and deduplicates digest case variants", async () => {
    const actual = "a".repeat(64);
    const other = "b".repeat(64);
    const at = "2026-02-16T10:00:00Z";
    const row = (result: string, expected: string) => ({
      algorithm: "SHA-256", hash_value: actual, computed_at: at,
      verification: { result, verified_against: expected, verified_at: at },
    });
    const project = { hash_history: { files: { image: [
      row("match", actual), row("mismatch", other),
      row("match", actual.toUpperCase()), row("mismatch", other.toUpperCase()),
    ] } } } as unknown as FFXProject;
    mockInvoke.mockResolvedValue(makeStats());
    await seedDatabaseFromProject(project);
    expect(dbSyncMocks.insertHashAsync).toHaveBeenCalledTimes(1);
    const { id: hashId } = dbSyncMocks.insertHashAsync.mock.calls[0][0];
    expect(dbSyncMocks.insertVerification.mock.calls.map(([v]) => v)).toEqual([
      expect.objectContaining({ hashId, result: "match", verifiedAt: at, expectedHash: actual }),
      expect.objectContaining({ hashId, result: "mismatch", verifiedAt: at, expectedHash: other }),
    ]);
  });

  it("never seeds a stored reference as a computation or substitutes a migration date", async () => {
    const digest = "e".repeat(32);
    const ref = { hash_value: digest, algorithm: "MD5", source: "stored" };
    const project = { hash_history: { files: { image: [
      { ...ref, computed_at: "1970-01-01T00:00:00.000Z" },
      { ...ref, computed_at: "", timestamp_recorded: false },
      { ...ref, computed_at: "2026-12-25 6:8:3", timestamp_recorded: true },
      { ...ref, source: "computed", computed_at: "2026-12-26T10:00:00.000Z" },
    ] } } } as unknown as FFXProject;
    mockInvoke.mockResolvedValue(makeStats());
    await seedDatabaseFromProject(project);
    expect(dbSyncMocks.insertHashAsync).toHaveBeenCalledTimes(1);
    expect(dbSyncMocks.insertHashAsync.mock.calls[0][0].computedAt).toBe("2026-12-26T10:00:00.000Z");
    expect(dbSyncMocks.insertVerification).not.toHaveBeenCalled();
  });

  it("never promotes unverified, self-referenced or history-only cache flags", async () => {
    const digest = "a".repeat(64);
    const valid = { algorithm: "SHA-256", hash: digest, verified: true, verified_against: digest,
      computed_at: "2026-02-16T10:00:00Z", comparison_source: "stored" };
    const project = { evidence_cache: { computed_hashes: {
      missing: { ...valid, verified_against: undefined },
      historical: { ...valid, comparison_source: "history" },
      unknown: { ...valid, verified: null },
      wrong: { ...valid, verified: false },
      untimed: { ...valid, computed_at: "bad time" },
    } } } as unknown as FFXProject;
    mockInvoke.mockResolvedValue(makeStats());
    await seedDatabaseFromProject(project);
    expect(dbSyncMocks.insertVerification).not.toHaveBeenCalled();
  });
});

describe("restoreSessionClosures", () => {
  it("restores only matching, closed examiner sessions from the paired database", async () => {
    const at = "2026-02-16T10:00:00Z";
    const end = "2026-02-16T10:03:00Z";
    const session = (id: string) => ({ session_id: id, started_at: at, user: "A", app_version: "1", ended_at: null });
    const row = (id: string) => ({ sessionId: id, startedAt: at, user: "A", appVersion: "1", endedAt: end, durationSeconds: 180 });
    const project = { sessions: ["ok", "other", "crash", "invalid", "new"].map(session) } as FFXProject;
    mockInvoke.mockResolvedValue([row("ok"), { ...row("other"), user: "B" },
      { ...row("crash"), endedAt: null }, { ...row("invalid"), durationSeconds: 150 },
      { ...row("new"), startedAt: end }]);
    await restoreSessionClosures(project);
    expect(project.sessions.map(s => s.ended_at)).toEqual([end, null, null, null, null]);
    expect(project.sessions[0].duration_seconds).toBe(180);
  });
});
