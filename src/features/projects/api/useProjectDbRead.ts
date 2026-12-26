// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * Database read/seed layer: populates the .ffxdb from the loaded .cffx
 * project state so FTS5 search, querying, and audit trails are available
 * for projects created before .ffxdb support was added.
 *
 * Called once after `project_db_open` succeeds during project load.
 * Project loading waits for seeding before starting a new session.
 * Seeding failures are non-fatal.
 */

import { invoke } from "@/infrastructure/tauri/invoke";
import { logger } from "@/utils/logger";
import { recoverAnnotations } from "./annotationRecovery";
import { dbSync } from "./useProjectDbSync";
import { generateId } from "@/types/project";
import type { CaseDocument } from "@/types";
import type { FFXProject } from "@/types/project";
import { projectDigestAlgorithm, recordedComparison } from "@/types/hash";
import type { DbEvidenceFile, DbProjectSession, ProjectDbStats } from "@/types/projectDb";
import { buildLocalFileHashSourceFields } from "@/utils/hashSourceIdentity";

const log = logger.scope("DbRead");

// Session close is recorded in SQLite after the last JSON save. Restore the
// exact matching closure on reopen without synthesizing ends for crashes.
export async function restoreSessionClosures(project: FFXProject): Promise<void> {
  if (!project.sessions?.some(s => !s.ended_at)) return;
  try {
    const rows = await invoke<DbProjectSession[]>("project_db_get_sessions");
    const sessions = new Map(rows.map(s => [s.sessionId, s]));
    project.sessions = project.sessions.map(session => {
      const row = sessions.get(session.session_id);
      if (session.ended_at || !row?.endedAt || row.user !== session.user ||
          row.startedAt !== session.started_at || row.appVersion !== session.app_version) return session;
      const elapsed = Date.parse(row.endedAt) - Date.parse(row.startedAt);
      if (!Number.isFinite(elapsed) || elapsed < 0 ||
          (row.durationSeconds != null && row.durationSeconds !== Math.floor(elapsed / 1000))) return session;
      return { ...session, ended_at: row.endedAt, duration_seconds: row.durationSeconds ?? undefined };
    });
  } catch (err) {
    log.warn("Could not read prior session closures:", err);
  }
}

/**
 * Seed the .ffxdb with data from the loaded .cffx project.
 *
 * Strategy: check the current DB stats first — if tables are already populated,
 * skip seeding to avoid duplicate inserts. This makes the operation idempotent.
 */
export async function seedDatabaseFromProject(project: FFXProject): Promise<void> {
  await recoverAnnotations(project);
  try {
    // Get current DB stats to decide what needs seeding
    const stats = await invoke<ProjectDbStats>("project_db_get_stats");
    log.info("DB stats before seeding:", stats);

    // Seed bookmarks if DB is empty but project has them
    if (stats.totalBookmarks === 0 && project.bookmarks?.length > 0) {
      log.info(`Seeding ${project.bookmarks.length} bookmarks into .ffxdb`);
      for (const bookmark of project.bookmarks) {
        dbSync.upsertBookmark(bookmark);
      }
    }

    // Seed notes if DB is empty but project has them
    if (stats.totalNotes === 0 && project.notes?.length > 0) {
      log.info(`Seeding ${project.notes.length} notes into .ffxdb`);
      for (const note of project.notes) {
        dbSync.upsertNote(note);
      }
    }

    // Seed activity log if DB is empty but project has entries
    if (stats.totalActivities === 0 && project.activity_log?.length > 0) {
      log.info(`Seeding ${project.activity_log.length} activity entries into .ffxdb`);
      for (const entry of project.activity_log) {
        dbSync.insertActivity(entry);
      }
    }

    // Seed tags if DB is empty but project has them
    if (stats.totalTags === 0 && project.tags?.length > 0) {
      log.info(`Seeding ${project.tags.length} tags into .ffxdb`);
      for (const tag of project.tags) {
        dbSync.upsertTag(tag);
      }
    }

    // Seed users if DB is empty but project has them
    // Users MUST be seeded before sessions (FK: sessions.user → users.username)
    if (stats.totalUsers === 0 && project.users?.length > 0) {
      log.info(`Seeding ${project.users.length} users into .ffxdb`);
      for (const user of project.users) {
        dbSync.upsertUser({
          username: user.username,
          displayName: user.display_name,
          hostname: user.hostname,
          firstAccess: user.first_access,
          lastAccess: user.last_access,
        });
      }
    }

    // Seed sessions if DB is empty but project has them
    if (stats.totalSessions === 0 && project.sessions?.length > 0) {
      log.info(`Seeding ${project.sessions.length} sessions into .ffxdb`);
      for (const session of project.sessions) {
        dbSync.upsertSession({
          sessionId: session.session_id,
          user: session.user,
          startedAt: session.started_at,
          endedAt: session.ended_at ?? undefined,
          durationSeconds: session.duration_seconds,
          hostname: session.hostname,
          appVersion: session.app_version,
          summary: session.summary,
        });
      }
    }

    // Seed saved searches if DB is empty but project has them
    if (stats.totalSavedSearches === 0 && project.saved_searches?.length > 0) {
      log.info(`Seeding ${project.saved_searches.length} saved searches into .ffxdb`);
      for (const search of project.saved_searches) {
        dbSync.upsertSavedSearch(search);
      }
    }

    // Seed reports if DB is empty but project has them
    if (stats.totalReports === 0 && project.reports?.length > 0) {
      log.info(`Seeding ${project.reports.length} reports into .ffxdb`);
      for (const report of project.reports) {
        dbSync.insertReport(report);
      }
    }

    const evidenceFileIdsByPath = new Map<string, string>();

    // Seed evidence files from cache if DB is empty but cache has them
    const cachedFiles = project.evidence_cache?.discovered_files;
    if (stats.totalEvidenceFiles === 0 && cachedFiles && cachedFiles.length > 0) {
      log.info(`Seeding ${cachedFiles.length} evidence files from cache into .ffxdb`);
      const cachedAt = project.evidence_cache?.cached_at ?? new Date().toISOString();
      await dbSync.batchUpsertEvidenceFiles(cachedFiles.map((file) => {
        evidenceFileIdsByPath.set(file.path, file.path);
        return {
          id: file.path,
          path: file.path,
          filename: file.filename,
          containerType: file.container_type,
          totalSize: file.size,
          segmentCount: file.segment_count ?? 1,
          discoveredAt: cachedAt,
          created: file.created,
          modified: file.modified,
        };
      }));
    } else if (stats.totalEvidenceFiles > 0) {
      try {
        const evidenceFiles = await invoke<DbEvidenceFile[]>("project_db_get_evidence_files");
        for (const file of evidenceFiles) {
          evidenceFileIdsByPath.set(file.path, file.id);
        }
      } catch (err) {
        log.warn("Could not read evidence file IDs before hash seeding:", err);
      }
    }

    // Seed case documents from cache if DB is empty but cache has them.
    const cachedCaseDocuments = project.case_documents_cache?.documents;
    if (
      stats.totalCaseDocuments === 0 &&
      cachedCaseDocuments &&
      cachedCaseDocuments.length > 0
    ) {
      log.info(`Seeding ${cachedCaseDocuments.length} case documents from cache into .ffxdb`);
      for (const doc of cachedCaseDocuments) {
        dbSync.upsertCaseDocument(doc as CaseDocument);
      }
    }

    // Seed hashes from cache/history if DB has no hashes but the project has them.
    const hashEntries = new Map<string, {
      filePath: string;
      algorithm: string;
      hashValue: string;
      computedAt: string;
      comparisons: Map<string, { verifiedAt: string; result: string; expectedHash: string }>;
      hasHistoryComparison: boolean;
    }>();
    function collect(
      filePath: string, label: string, value: string, computedAt: string | undefined,
      comparison?: { result: string; verified_against: string; verified_at: string },
      cache = false,
    ) {
      const hashValue = value.trim();
      const algorithm = projectDigestAlgorithm(label, hashValue);
      if (!algorithm || !hashValue || !computedAt) return;
      const key = JSON.stringify([filePath, algorithm, hashValue.toLowerCase()]);
      const record = hashEntries.get(key) ?? {
        filePath, algorithm, hashValue, computedAt, comparisons: new Map(), hasHistoryComparison: false,
      };
      hashEntries.set(key, record);
      if (!comparison || (cache && record.hasHistoryComparison)) return;
      if (!cache) record.hasHistoryComparison = true;
      const event = recordedComparison(algorithm, hashValue, comparison);
      if (!event) return;
      // Comparisons against different references can share a timestamp.
      const eventKey = JSON.stringify([event.verified_at, event.verified_against.toLowerCase()]);
      if (!record.comparisons.has(eventKey)) {
        record.comparisons.set(eventKey, {
          verifiedAt: event.verified_at, expectedHash: event.verified_against, result: event.result,
        });
      }
    }
    // Import the full history before its summary. A repeated digest may have
    // several distinct verification events, even if there is one hash row.
    for (const [path, hashes] of Object.entries(project.hash_history?.files ?? {})) {
      for (const hash of hashes) {
        const row = hash as typeof hash & { source?: string; comparison_source?: string; timestamp_recorded?: boolean };
        // Reference values remain in the project and evidence metadata.
        if (row.source === "stored" || row.timestamp_recorded === false) continue;
        const comparable = (row.source == null || row.source === "computed" || row.source === "verified") &&
          (row.comparison_source == null || row.comparison_source === "stored");
        collect(path, row.algorithm, row.hash_value, row.computed_at, comparable ? row.verification : undefined);
      }
    }
    for (const [path, hash] of Object.entries(project.evidence_cache?.computed_hashes ?? {})) {
      const comparison = typeof hash.verified === "boolean" && hash.verified_against && hash.computed_at &&
        (hash.comparison_source == null || hash.comparison_source === "stored")
        ? { result: hash.verified ? "match" : "mismatch", verified_against: hash.verified_against, verified_at: hash.computed_at }
        : undefined;
      collect(path, hash.algorithm, hash.hash, hash.computed_at, comparison, true);
    }
    if (stats.totalHashes === 0 && hashEntries.size > 0) {
      log.info(`Seeding ${hashEntries.size} cached hashes into .ffxdb`);

      const missingEvidenceFiles = [...hashEntries.values()]
        .filter((hash) => !evidenceFileIdsByPath.has(hash.filePath))
        .map((hash) => ({
          filePath: hash.filePath,
          id: hash.filePath,
          path: hash.filePath,
          filename: hash.filePath.split(/[\\/]/).pop() || hash.filePath,
          containerType: "File",
          totalSize: 0,
          segmentCount: 1,
          discoveredAt: project.evidence_cache?.cached_at ?? new Date().toISOString(),
          created: undefined,
          modified: undefined,
        }));
      if (missingEvidenceFiles.length > 0) {
        await dbSync.batchUpsertEvidenceFiles(missingEvidenceFiles.map(({ filePath: _filePath, ...file }) => file));
        for (const file of missingEvidenceFiles) {
          evidenceFileIdsByPath.set(file.filePath, file.id);
        }
      }

      for (const hash of hashEntries.values()) {
        const hashRecordId = generateId();
        const fileId = evidenceFileIdsByPath.get(hash.filePath) ?? hash.filePath;
        await dbSync.insertHashAsync({
          id: hashRecordId,
          fileId,
          ...buildLocalFileHashSourceFields(hash.filePath),
          algorithm: hash.algorithm,
          hashValue: hash.hashValue,
          computedAt: hash.computedAt,
          source: "cached",
        });

        for (const { verifiedAt, result, expectedHash } of hash.comparisons.values()) {
          dbSync.insertVerification({
            id: generateId(),
            hashId: hashRecordId,
            verifiedAt,
            result,
            expectedHash,
            actualHash: hash.hashValue,
          });
        }
      }
    }

    log.info("Database seeding complete");
  } catch (err) {
    log.warn("Database seeding failed (non-fatal):", err);
    // Non-fatal: the .cffx is still the primary data source
  }
}
