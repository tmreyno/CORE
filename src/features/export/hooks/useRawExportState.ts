// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * useRawExportState — Raw disk image (.dd/.img) creation state and handler.
 */

import { requireManifest } from "@/features/acquisition/api/acquisitionManifest";
import { createEffect, createSignal, on } from "solid-js";
import { createRawImage, buildRawExportOptions } from "../api/rawExport";
import { formatBytes } from "../api/archiveCreate";
import { getErrorMessage } from "@/utils/errorUtils";
import { logger } from "@/utils/logger";

const log = logger.scope("RawExport");
import { joinPath } from "@/utils/pathUtils";
import {
  createActivity,
  updateProgress,
  completeActivity,
  failActivity,
} from "@/types/activity";
import type { ExportToast, ExportActivityCallbacks } from "./types";
import type { ExportCommonState } from "./useExportCommon";
import { handleAcquisitionComplete, startAcquisitionRecord } from "./companionHelper";
import { dbSync } from "@/features/projects/state/useProjectDbSync";
import type { DbExportRecord } from "@/types/projectDb";
import { canUseDesktopExportEngine } from "./desktopRuntimeGuard";

export interface UseRawExportStateOptions extends ExportActivityCallbacks {
  toast: ExportToast;
  common: ExportCommonState;
  caseNumber?: string;
  examinerName?: string;
  systemStats?: { hostname?: string; systemModel?: string; systemSerialNumber?: string; systemManufacturer?: string; osName?: string; osVersion?: string } | null;
}

export function useRawExportState(options: UseRawExportStateOptions) {
  const { toast, common } = options;

  // === Raw Export State ===
  const [rawZeroFill, setRawZeroFill] = createSignal(false);
  createEffect(on(common.sources, () => setRawZeroFill(false), { defer: true }));
  const [rawVerifyAfterWrite, setRawVerifyAfterWrite] = createSignal(true);
  const [rawComputeMd5, setRawComputeMd5] = createSignal(true);
  const [rawComputeSha1, setRawComputeSha1] = createSignal(false);
  const [rawComputeSha256, setRawComputeSha256] = createSignal(true);
  const [rawSegmentSize, setRawSegmentSize] = createSignal(2048);
  const [rawImageName, setRawImageName] = createSignal("evidence");
  const [rawCaseNumber, setRawCaseNumber] = createSignal("");
  const [rawEvidenceNumber, setRawEvidenceNumber] = createSignal("");
  const [rawExaminerName, setRawExaminerName] = createSignal("");
  const [rawDescription, setRawDescription] = createSignal("");
  const [rawNotes, setRawNotes] = createSignal("");

  // ─── Handler ────────────────────────────────────────────────────────────

  const handleCreateRawImage = async () => {
    if (!canUseDesktopExportEngine(toast)) return;

    log.info(`Starting Raw image: ${rawImageName()}.dd, MD5=${rawComputeMd5()}, SHA1=${rawComputeSha1()}, SHA256=${rawComputeSha256()}, sources=${common.sources().length}`);
    common.setIsProcessing(true);
    common.setIsAcquiring(true);

    const outputPath = joinPath(common.destination(), rawImageName());
    const shouldRestoreMounts = common.hasDriveSources() && common.mountDrivesReadOnly();

    const activity = createActivity("export", outputPath, common.sources().length, {
      operation: "Raw Disk Image Creation (.dd)",
    });

    options.onActivityCreate?.(activity);

    const acquisitionStartedAt = new Date().toISOString();
    const capturedSources = [...common.sources()];
    const exportId = `raw-${Date.now()}`;
    let dbRecord: DbExportRecord = {
      id: exportId,
      exportType: "raw",
      sourcePathsJson: JSON.stringify(capturedSources),
      destination: outputPath,
      status: "in_progress",
      startedAt: acquisitionStartedAt,
      initiatedBy: rawExaminerName() || "",
      totalFiles: 0,
      totalBytes: 0,
      encrypted: false,
      archiveFormat: "dd",
      optionsJson: JSON.stringify({
        computeMd5: rawComputeMd5(),
        computeSha1: rawComputeSha1(),
        computeSha256: rawComputeSha256(),
        segmentSize: rawSegmentSize(),
        zeroFillUnreadable: rawZeroFill(),
        verifyAfterWrite: rawVerifyAfterWrite(),
      }),
    };

    try {
      const rawOptions = buildRawExportOptions({
        sourcePaths: common.sources(),
        outputPath,
        computeMd5: rawComputeMd5(),
        computeSha1: rawComputeSha1(),
        computeSha256: rawComputeSha256(),
        caseNumber: rawCaseNumber() || undefined,
        evidenceNumber: rawEvidenceNumber() || undefined,
        examinerName: rawExaminerName() || undefined,
        description: rawDescription() || undefined,
        notes: rawNotes() || undefined,
      });

      rawOptions.zeroFillUnreadable = rawZeroFill();
      rawOptions.verifyAfterWrite = rawVerifyAfterWrite();
      if (rawSegmentSize() > 0) {
        rawOptions.segmentSize = rawSegmentSize() * 1024 * 1024;
      }

      // Track in DB
      await dbSync.insertExport(dbRecord);

      const acqRecord = startAcquisitionRecord({
        acquisitionType: "raw",
        outputPath,
        sources: capturedSources,
        caseNumber: options.caseNumber,
        examiner: options.examinerName,
        hostname: options.systemStats?.hostname,
        systemModel: options.systemStats?.systemModel,
        systemSerialNumber: options.systemStats?.systemSerialNumber,
        systemManufacturer: options.systemStats?.systemManufacturer,
      });

      const result = await createRawImage(rawOptions, (prog) => {
        options.onActivityUpdate?.(
          activity.id,
          updateProgress(activity, {
            bytesProcessed: prog.bytesWritten,
            bytesTotal: prog.totalBytes,
            percent: prog.percent,
            currentFile: prog.currentFile || prog.phase,
          }),
        );
      });

      if (!Number.isSafeInteger(result.bytesWritten) || result.bytesWritten <= 0 ||
          (rawOptions.verifyAfterWrite !== false && !/^[a-f0-9]{64}$/i.test(result.verifiedSha256 ?? ""))) {
        throw new Error("The desktop backend did not confirm SHA-256 readback.");
      }
      const verified = rawOptions.verifyAfterWrite !== false;
      const manifest = requireManifest(result.manifest, verified);
      const verifyStatus = verified ? " | Verified (SHA-256)" : " | Verification skipped";

      options.onActivityUpdate?.(activity.id, completeActivity(activity));
      const hashInfo = result.sha256Hash
        ? ` | SHA-256: ${result.sha256Hash.substring(0, 16)}...`
        : result.md5Hash
          ? ` | MD5: ${result.md5Hash.substring(0, 16)}...`
          : "";
      const durationSec = (result.durationMs / 1000).toFixed(1);
      log.info(`Raw image created: ${formatBytes(result.bytesWritten)}, ${result.segmentsCreated} segment(s) in ${durationSec}s${verifyStatus}`);
      toast.success(
        "Raw Image Created",
        `Raw image created (${formatBytes(result.bytesWritten)}, ${result.segmentsCreated} segment${result.segmentsCreated !== 1 ? "s" : ""})${hashInfo}${verifyStatus}`,
      );
      options.onComplete?.(result.outputPath);

      const recorded = await dbSync.updateExport({
        ...dbRecord,
        status: "completed",
        optionsJson: JSON.stringify({ ...JSON.parse(dbRecord.optionsJson ?? "{}"), manifest, mediaSha256: result.verifiedSha256, verifyResult: verified ? "verified" : "skipped" }),
        completedAt: new Date().toISOString(),
        totalBytes: result.bytesWritten,
        totalFiles: result.filesIncluded,
        manifestHash: manifest.sha256,
      });

      if (recorded === false) {
        toast.warning("Project receipt unavailable", "Preserve this manifest SHA-256 separately. " + manifest.sha256);
      }
      handleAcquisitionComplete({
        manifest,
        acquisitionType: "raw",
        outputPath: result.outputPath,
        sources: capturedSources,
        caseNumber: rawCaseNumber(),
        evidenceNumber: rawEvidenceNumber(),
        examiner: rawExaminerName(),
        description: rawDescription(),
        notes: rawNotes(),
        format: "dd",
        totalBytes: result.bytesWritten,
        totalFiles: result.filesIncluded,
        segmentSize: rawSegmentSize() > 0 ? rawSegmentSize() * 1024 * 1024 : 0,
        md5: result.md5Hash || undefined,
        sha1: result.sha1Hash || undefined,
        sha256: result.verifiedSha256 || result.sha256Hash || undefined,
        startedAt: acquisitionStartedAt,
        completedAt: new Date().toISOString(),
        durationMs: result.durationMs,
        verifyResult: verified ? "verified" : "skipped",
        collectionId: acqRecord.collectionId,
        itemId: acqRecord.itemId,
        hostname: options.systemStats?.hostname,
        systemModel: options.systemStats?.systemModel,
        systemSerialNumber: options.systemStats?.systemSerialNumber,
        systemManufacturer: options.systemStats?.systemManufacturer,
        osName: options.systemStats?.osName,
        osVersion: options.systemStats?.osVersion,
      });
    } catch (error: unknown) {
      log.error(`Raw image creation failed: ${getErrorMessage(error)}`);
      options.onActivityUpdate?.(activity.id, failActivity(activity, getErrorMessage(error)));
      toast.error("Raw Image Creation Failed", getErrorMessage(error));
      await dbSync.updateExport?.({
        ...dbRecord,
        status: /\bcancel(?:led|ed)\b/i.test(getErrorMessage(error)) ? "cancelled" : "failed",
        completedAt: new Date().toISOString(),
        error: getErrorMessage(error),
      });
    } finally {
      setRawZeroFill(false);
      common.setIsAcquiring(false);
      common.clearAllSources();
      setRawImageName("evidence");
      common.setIsProcessing(false);
      if (shouldRestoreMounts) {
        common.restoreAllDriveMounts();
      }
    }
  };

  // ─── Reset ──────────────────────────────────────────────────────────────

  const resetRawState = () => {
    setRawVerifyAfterWrite(true);
    setRawComputeMd5(true);
    setRawComputeSha1(false);
    setRawComputeSha256(true);
    setRawSegmentSize(2048);
    setRawImageName("evidence");
    setRawCaseNumber("");
    setRawEvidenceNumber("");
    setRawExaminerName("");
    setRawDescription("");
    setRawNotes("");
  };

  return {
    // Raw state
    rawZeroFill, setRawZeroFill,
    rawVerifyAfterWrite,
    setRawVerifyAfterWrite,
    rawComputeMd5,
    setRawComputeMd5,
    rawComputeSha1,
    setRawComputeSha1,
    rawComputeSha256,
    setRawComputeSha256,
    rawSegmentSize,
    setRawSegmentSize,
    rawImageName,
    setRawImageName,
    rawCaseNumber,
    setRawCaseNumber,
    rawEvidenceNumber,
    setRawEvidenceNumber,
    rawExaminerName,
    setRawExaminerName,
    rawDescription,
    setRawDescription,
    rawNotes,
    setRawNotes,

    // Handler
    handleCreateRawImage,

    // Reset
    resetRawState,
  } as const;
}

export type RawExportState = ReturnType<typeof useRawExportState>;
