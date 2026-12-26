// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * useWizardActions — Action functions for the Report Wizard.
 *
 * Contains navigation, preset application, preview generation,
 * report export, report building, and project-data seeding lifecycle.
 * Must be called within a component's reactive scope (WizardProvider).
 */

import { bookmarkFinding } from "./utils/bookmarkFinding";
import { revisionConfig, restoreRevision } from "./revision";
import { onMount, untrack } from "solid-js";
import * as commonNative from "@/api/native";
import * as native from "@/features/reporting/api/native";
import { save } from "@tauri-apps/plugin-dialog";
import {
  FORENSIC_REPORT_PACKAGE_SCHEMA_VERSION,
  buildForensicReportPackageFilename,
} from "../types";
import type {
  CaseInfo,
  Finding,
  ForensicReport,
  ForensicReportPackage,
  OutputFormat,
} from "../types";
import { REPORT_PRESETS, type ReportPreset } from "../constants";
import { getPreference } from "@/features/settings/components/preferences";
import type { WizardStep, ReportWizardProps } from "./types";
import type { WizardState } from "./useWizardState";
import { nativeReport } from "./utils/nativeReport";
import { buildForensicReport } from "./utils/reportBuilder";
import { extractReportEvidenceFromProjectDb } from "../../../api/report";
import { dbSync } from "@/features/projects/api/useProjectDbSync";
import { persistCocItemsToDb, loadCocItemsFromDb } from "@/features/chain-of-custody/index";
import { generateId, nowISO } from "@/types/project";
import type { ProjectReportRecord } from "@/types/project";
import { joinPath } from "@/utils/pathUtils";
import { logger } from "@/utils/logger";
import { isTauri } from "@/utils/platform";

const log = logger.scope("ReportWizard");
const BROWSER_REPORT_EXPORT_MESSAGE =
  "Report export is available in the desktop app.";
const BROWSER_REPORT_PREVIEW_MESSAGE =
  "Report preview is available in the desktop app.";

// =============================================================================
// ACTIONS INTERFACE
// =============================================================================

export interface WizardActions {
  goToStep: (step: WizardStep) => void;
  nextStep: () => void;
  prevStep: () => void;
  applyPreset: (presetId: ReportPreset) => void;
  generatePreview: () => Promise<void>;
  exportReport: () => Promise<void>;
  exportStandardPackage: () => Promise<void>;
  buildReport: () => ForensicReport;
}

// =============================================================================
// ACTIONS CREATION
// =============================================================================

export function useWizardActions(
  state: WizardState,
  props: ReportWizardProps,
): WizardActions {

  // ==========================================================================
  // NAVIGATION
  // ==========================================================================

  const goToStep = (step: WizardStep) => state.setCurrentStep(step);

  const nextStep = () => {
    const steps = state.activeSteps();
    const idx = steps.findIndex((s) => s.id === state.currentStep());
    if (idx < steps.length - 1) {
      state.setCurrentStep(steps[idx + 1].id);
    }
  };

  const prevStep = () => {
    const steps = state.activeSteps();
    const idx = steps.findIndex((s) => s.id === state.currentStep());
    if (idx > 0) {
      state.setCurrentStep(steps[idx - 1].id);
    }
  };

  // ==========================================================================
  // PRESET
  // ==========================================================================

  const applyPreset = (presetId: ReportPreset) => {
    state.setSelectedPreset(presetId);
    const preset = REPORT_PRESETS.find((p) => p.id === presetId);
    if (preset) {
      state.setMetadata((prev) => ({ ...prev, classification: preset.defaultClassification }));
      state.setEnabledSections(preset.defaultSections);
    }
  };

  // ==========================================================================
  // PREVIEW
  // ==========================================================================

  const generatePreview = async () => {
    state.setPreviewLoading(true);
    try {
      if (!isTauri) {
        state.setPreviewHtml(`<div style="color: red; padding: 20px;">${BROWSER_REPORT_PREVIEW_MESSAGE}</div>`);
        return;
      }

      const report = buildReport();
      const html = await native.previewReport({ report: nativeReport(report) });
      state.setPreviewHtml(html);
    } catch (e) {
      log.error("Preview failed:", e);
      state.setPreviewHtml(`<div style="color: red; padding: 20px;">Preview failed: ${e}</div>`);
    } finally {
      state.setPreviewLoading(false);
    }
  };

  // ==========================================================================
  // EXPORT
  // ==========================================================================

  const exportReport = async () => {
    state.setExporting(true);
    state.setExportError(null);

    try {
      if (!isTauri) {
        state.setExportError(BROWSER_REPORT_EXPORT_MESSAGE);
        return;
      }

      const report = buildReport();
      const format = state.outputFormats().find((f) => f.format === state.selectedFormat());

      // Open save dialog
      const path = await save({
        title: "Save Report",
        defaultPath: joinPath(props.exportsPath || "", `${report.metadata.report_number.replace(/[\\/]/g, "_")}.${format?.extension || "pdf"}`),
        filters: format ? [{ name: format.name, extensions: [format.extension] }] : [],
      });

      if (!path) {
        state.setExporting(false);
        return;
      }

      // Generate report
      const outputPath = await native.generateReport({
        report: nativeReport(report),
        format: state.selectedFormat(),
        outputPath: path,
      });

      // Write-through to .ffxdb for report history tracking
      const reportRecord: ProjectReportRecord = {
        id: generateId(),
        title: report.metadata.title || "Forensic Report",
        report_type: "detailed",
        format: state.selectedFormat().toLowerCase() as ProjectReportRecord["format"],
        output_path: outputPath,
        generated_at: nowISO(),
        generated_by: report.examiner?.name || "unknown",
        status: "completed",
        config: revisionConfig(state),
      };
      dbSync.insertReport(reportRecord);

      // Persist COC data to .ffxdb
      const rt = state.reportType();
      if (rt === "chain_of_custody" && state.cocItems().length > 0) {
        await persistCocItemsToDb(state.cocItems());
      }

      props.onGenerated?.(outputPath, state.selectedFormat(), reportRecord);
      props.onClose();
    } catch (e) {
      log.error("Export failed:", e);
      state.setExportError(String(e));

      // Record failed export in .ffxdb for audit trail
      const failedRecord: ProjectReportRecord = {
        id: generateId(),
        title: state.metadata().title || "Forensic Report",
        report_type: "detailed",
        format: state.selectedFormat().toLowerCase() as ProjectReportRecord["format"],
        generated_at: nowISO(),
        generated_by: state.examiner().name || "unknown",
        status: "failed",
        error: String(e),
      };
      dbSync.insertReport(failedRecord);
    } finally {
      state.setExporting(false);
    }
  };

  const exportStandardPackage = async () => {
    state.setExporting(true);
    state.setExportError(null);

    try {
      if (!isTauri) {
        state.setExportError(BROWSER_REPORT_EXPORT_MESSAGE);
        return;
      }

      const report = buildReport();
      const path = await save({
        title: "Save Standard Report Package",
        defaultPath: buildForensicReportPackageFilename({
          caseNumber: report.case_info.case_number || props.caseNumber,
          reportNumber: report.metadata.report_number,
          title: report.metadata.title,
        }),
        filters: [{ name: "Standard Report Package", extensions: ["json"] }],
      });

      if (!path) {
        state.setExporting(false);
        return;
      }

      const reportPackage: ForensicReportPackage = {
        schema_version: FORENSIC_REPORT_PACKAGE_SCHEMA_VERSION,
        source: {
          app_name: "CORE-FFX",
          app_version: typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : undefined,
          exported_at: nowISO(),
          project_name: props.projectName,
          case_number: report.case_info.case_number || props.caseNumber,
          case_name: report.case_info.case_name || props.caseName,
        },
        report,
      };

      await commonNative.writeTextFile({
        path,
        content: JSON.stringify(reportPackage, null, 2),
      });

      const record: ProjectReportRecord = {
        id: generateId(), title: report.metadata.title || "Report package",
        report_type: "custom", format: "json", output_path: path, generated_at: nowISO(),
        generated_by: report.examiner?.name || "unknown", status: "completed", config: revisionConfig(state),
      };
      dbSync.insertReport(record);
      props.onGenerated?.(path, "json package", record);
    } catch (e) {
      log.error("Standard package export failed:", e);
      state.setExportError(String(e));
    } finally {
      state.setExporting(false);
    }
  };

  // ==========================================================================
  // REPORT BUILDING
  // ==========================================================================

  const buildReport = (): ForensicReport => {
    const base = buildForensicReport({
      metadata: state.metadata,
      caseInfo: state.caseInfo,
      examiner: state.examiner,
      executiveSummary: state.executiveSummary,
      scope: state.scope,
      methodology: state.methodology,
      conclusions: state.conclusions,
      findings: state.findings,
      chainOfCustody: state.chainOfCustody,
      groupedEvidence: state.groupedEvidence,
      selectedEvidence: state.selectedEvidence,
      examinerSignature: state.examinerSignature,
      examinerSignedDate: state.examinerSignedDate,
      supervisorName: state.supervisorName,
      supervisorSignature: state.supervisorSignature,
      supervisorSignedDate: state.supervisorSignedDate,
      digitalSignatureConfirmed: state.digitalSignatureConfirmed,
      approvalNotes: state.approvalNotes,
      fileInfoMap: props.fileInfoMap,
      fileHashMap: props.fileHashMap,
      fileStatusMap: props.fileStatusMap,
      projectTimeline: state.projectTimeline,
      appendicesEnabled: state.enabledSections().appendices,
      projectDbEvidence: state.projectDbEvidence,
    });

    // Attach report type and type-specific data
    base.report_type = state.reportType();
    const rt = state.reportType();
    if (rt === "chain_of_custody") {
      base.coc_items = state.cocItems();
    } else if (rt === "investigative_activity") {
      base.iar_data = { summary: state.iarSummary(), entries: state.iarEntries() };
    } else if (rt === "user_activity") {
      base.user_activity = state.userActivityData();
    } else if (rt === "timeline") {
      base.timeline_report = state.timelineReportData();
    }

    return base;
  };

  // ==========================================================================
  // LIFECYCLE: PROJECT DATA SEEDING
  // ==========================================================================

  // The schema form takes its initial values during render. Seed it before
  // the first step mounts so an edit cannot replace restored revision data.
  untrack(() => {
    if (props.revision) return restoreRevision(state, props.revision);
    // --- Case Info: seed from project data ---
    const caseUpdates: Partial<CaseInfo> = {};

    // Project name → case_name (if not already set)
    if (props.projectName && !state.caseInfo().case_name) {
      caseUpdates.case_name = props.projectName;
    }

    // Project description → case description
    if (props.projectDescription && !state.caseInfo().description) {
      caseUpdates.description = props.projectDescription;
    }

    // Extract case number from case documents cache (first match wins)
    if (!state.caseInfo().case_number || state.caseInfo().case_number === (getPreference("caseNumberPrefix") || "")) {
      const caseDocs = props.caseDocumentsCache;
      if (caseDocs && caseDocs.length > 0) {
        const extracted = caseDocs.find(d => d.case_number)?.case_number;
        if (extracted) {
          caseUpdates.case_number = extracted;
        }
      }
    }

    // Agency from preferences
    const prefAgency = getPreference("defaultAgency");
    if (prefAgency && !state.caseInfo().agency) {
      caseUpdates.agency = prefAgency;
    }

    // Exam dates from sessions (earliest start, latest end)
    const sessions = props.sessions;
    if (sessions && sessions.length > 0) {
      if (!state.caseInfo().exam_start_date) {
        const earliest = sessions
          .map(s => s.started_at)
          .filter(Boolean)
          .sort()[0];
        if (earliest) {
          caseUpdates.exam_start_date = earliest.split("T")[0]; // date-only
        }
      }
      if (!state.caseInfo().exam_end_date) {
        const latestEnd = sessions
          .map(s => s.ended_at)
          .filter((d): d is string => !!d)
          .sort()
          .pop();
        if (latestEnd) {
          caseUpdates.exam_end_date = latestEnd.split("T")[0];
        }
      }
    }

    if (Object.keys(caseUpdates).length > 0) {
      state.setCaseInfo(prev => ({ ...prev, ...caseUpdates }));
    }

    // --- Metadata: seed generated_by from examiner name ---
    if (state.examiner().name) {
      state.setMetadata(prev => ({
        ...prev,
        generated_by: `${state.examiner().name} via FFX`,
      }));
    }

    // --- Evidence: auto-select all items ---
    if (props.files.length > 0 && state.selectedEvidence().size === 0) {
      const allPrimaries = state.groupedEvidence().map(g => g.primaryFile.path);
      state.setSelectedEvidence(new Set(allPrimaries));
    }

    // Session activity belongs in the timeline. Only explicit custody
    // records document a transfer between people.

    // --- Findings: seed from bookmarks and notes ---
    if (props.initialFindings?.length) state.setFindings(props.initialFindings);
    else if (state.findings().length === 0) {
      const autoFindings: Finding[] = [];

      // Bookmarks with notes become findings
      const bookmarks = props.bookmarks;
      if (bookmarks && bookmarks.length > 0) {
        for (const bm of bookmarks) {
          if (bm.notes?.trim() || bm.tags?.some(t=>t!=="Reviewed")) autoFindings.push(bookmarkFinding(bm));
        }
      }

      // Notes with high/critical priority become findings
      const notes = props.notes;
      if (notes && notes.length > 0) {
        for (const note of notes) {
          if (note.priority === "high" || note.priority === "critical") {
            autoFindings.push({
              id: `finding-note-${note.id}`,
              title: note.title,
              severity: note.priority === "critical" ? "Critical" : "High",
              category: note.tags?.find(t=>t!=="Reviewed") || "Note",
              description: note.content,
              artifact_paths: note.target_path ? [note.target_path] : [],
              timestamps: [note.created_at],
              evidence_refs: [],
              analysis: "",
            });
          }
        }
      }

      if (autoFindings.length > 0) {
        state.setFindings(autoFindings);
      }
    }

    log.info("Project data seeding complete", {
      caseUpdates: Object.keys(caseUpdates),
      evidenceAutoSelected: state.selectedEvidence().size,
      custodyRecords: state.chainOfCustody().length,
      findingsSeeded: state.findings().length,
    });
  });

  // ==========================================================================
  // LIFECYCLE: LOAD PROJECT DB ENGINE EVIDENCE
  // ==========================================================================

  onMount(async () => {
    try {
      const projectDbEvidence = await extractReportEvidenceFromProjectDb();
      state.setProjectDbEvidence(projectDbEvidence);
      log.info("Loaded project DB engine evidence for report appendices", {
        hashRecords: projectDbEvidence.hashRecords.length,
        artifacts: projectDbEvidence.artifacts.length,
        sourceAnalyses: projectDbEvidence.sourceAnalyses.length,
      });
    } catch (e) {
      log.warn("Could not load project DB engine evidence for report appendices:", e);
      state.setProjectDbEvidence(null);
    }
  });

  // ==========================================================================
  // LIFECYCLE: LOAD OUTPUT FORMATS
  // ==========================================================================

  onMount(async () => {
    try {
      const formats = await native.getOutputFormats<OutputFormat[]>();
      state.setOutputFormats(formats);
    } catch (e) {
      log.error("Failed to get output formats:", e);
      // Set defaults
      state.setOutputFormats([
        { format: "Pdf", name: "PDF", description: "Portable Document Format", extension: "pdf", supported: true },
        { format: "Html", name: "HTML", description: "Web page format", extension: "html", supported: true },
        { format: "Markdown", name: "Markdown", description: "Markdown text format", extension: "md", supported: true },
      ]);
    }
  });

  // ==========================================================================
  // LIFECYCLE: LOAD COC FROM DB
  // ==========================================================================

  onMount(async () => {
    const caseNum = state.caseInfo().case_number || undefined;
    try {
      const dbCocItems = await loadCocItemsFromDb(caseNum);
      if (!props.revision && dbCocItems.length > 0) {
        state.setCocItems(dbCocItems);
        log.info(`Loaded ${dbCocItems.length} COC items from .ffxdb`);
      }
    } catch (e) {
      log.warn("Could not load COC items from DB:", e);
    }
  });

  // ==========================================================================
  // RETURN ACTIONS
  // ==========================================================================

  return {
    goToStep,
    nextStep,
    prevStep,
    applyPreset,
    generatePreview,
    exportReport,
    exportStandardPackage,
    buildReport,
  };
}
