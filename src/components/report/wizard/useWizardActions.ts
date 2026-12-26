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

import { reportHistoryRow } from "../../../report/history";
import { bookmarkFinding } from "./utils/bookmarkFinding";
import { revisionConfig, restoreRevision } from "./revision";
import { createEffect, getOwner, onCleanup, onMount, untrack } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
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
import { getPreference } from "../../preferences";
import type { WizardStep, ReportWizardProps } from "./types";
import type { WizardState } from "./useWizardState";
import { orderTimeline } from "../../../utils/timelineOrder";
import { reportSources } from "./utils/evidenceUtils";
import { validateReport } from "./utils/reportValidation";
import { nativeReport } from "./utils/nativeReport";
import { buildForensicReport } from "./utils/reportBuilder";
import { extractReportEvidenceFromProjectDb } from "../../../report/api";
import { dbSync, type ReportProjectScope } from "../../../hooks/project/useProjectDbSync";
import { persistCocItemsToDb, loadCocItemsFromDb } from "./cocDbSync";
import { generateId, nowISO } from "../../../types/project";
import type { ProjectReportRecord } from "../../../types/project";
import { joinPath } from "../../../utils/pathUtils";
import { logger } from "../../../utils/logger";
import { isTauri } from "../../../utils/platform";

const log = logger.scope("ReportWizard");
const BROWSER_REPORT_EXPORT_MESSAGE =
  "Report export is available in the desktop app.";
const BROWSER_REPORT_PREVIEW_MESSAGE =
  "Report preview is available in the desktop app.";

// =============================================================================
// ACTIONS INTERFACE
// =============================================================================

export interface WizardActions {
  requireReportScope: () => ReportProjectScope | undefined;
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
  // Bind at wizard creation, before any async project data is read. A matching
  // case number alone cannot distinguish copies, reopened cases or examiners.
  const initial = untrack(() => props.projectScope);
  const reportScope = initial ? { ...initial } : undefined;
  let disposed = false;
  if (getOwner()) onCleanup(() => { disposed = true; });
  const current = () => {
    const active = props.projectScope;
    return !disposed && initial !== null && active !== null &&
      active?.projectId === reportScope?.projectId && active?.projectPath === reportScope?.projectPath &&
      active?.sessionId === reportScope?.sessionId && active?.user === reportScope?.user;
  };
  const requireCurrent = () => {
    if (!current()) throw new Error("The original project session is unavailable. Save or reopen the project and start a new report.");
    return reportScope;
  };
  if (initial !== undefined) createEffect(() => {
    if (!disposed && !current() && (initial !== null || props.projectScope !== null)) props.onClose();
  });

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

  let custodyLoadError: string | undefined = "Custody records are still loading.";
  function exportSnapshot() {
    requireCurrent();
    if (state.reportType() === "chain_of_custody" && custodyLoadError) throw new Error(custodyLoadError);
    const report = buildReport();
    validateReport(report, state.selectedEvidence());
    // Freeze the values sent to IPC together before the asynchronous file picker.
    return JSON.parse(JSON.stringify(report)) as ForensicReport;
  }

  // An older render can complete after the user has changed the report.
  let previewRevision = 0;
  const generatePreview = async () => {
    const revision = ++previewRevision;
    state.setPreviewLoading(true);
    try {
      if (!isTauri) {
        state.setPreviewHtml(`<div style="color: red; padding: 20px;">${BROWSER_REPORT_PREVIEW_MESSAGE}</div>`);
        return;
      }

      const report = exportSnapshot();
      const html = await invoke<string>("preview_report", { report: nativeReport(report) });
      if (revision === previewRevision && current()) state.setPreviewHtml(html);
    } catch (e) {
      if (revision !== previewRevision || disposed) return;
      log.error("Preview failed:", e);
      const message = String(e).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
      state.setPreviewHtml(`<div style="color: red; padding: 20px;">Preview failed: ${message}</div>`);
    } finally {
      if (revision === previewRevision) state.setPreviewLoading(false);
    }
  };

  // ==========================================================================
  // EXPORT
  // ==========================================================================

  const exportReport = () => saveReport(false);
  const exportStandardPackage = () => saveReport(true);

  async function saveReport(portable: boolean) {
    if (state.exporting?.()) return;
    state.setExporting(true);
    state.setExportError(null);
    let history: Pick<ProjectReportRecord, "id" | "title" | "report_type" | "format" | "generated_by"> | undefined;
    let custodySaved = false;
    let exported = false;
    try {
      if (!isTauri) {
        state.setExportError(BROWSER_REPORT_EXPORT_MESSAGE);
        return;
      }
      const selected = state.selectedFormat();
      const format = state.outputFormats().find(f => f.format === selected);
      const report = exportSnapshot();
      const config = revisionConfig(state);
      history = {
        id: generateId(),
        title: report.metadata.title || "Forensic Report",
        report_type: report.report_type === "timeline" ? "timeline"
          : report.report_type === "forensic_examination" && !portable ? "detailed" : "custom",
        format: portable ? "json" : selected.toLowerCase() as ProjectReportRecord["format"],
        generated_by: report.examiner.name || "unknown",
      };
      if (!portable && !format?.supported) throw new Error("Choose a supported output format.");
      const extension = portable ? "json" : format!.extension;
      const reportPackage: ForensicReportPackage | undefined = portable ? {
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
      } : undefined;
      const path = await save({
        title: portable ? "Save Standard Report Package" : "Save Report",
        defaultPath: portable ? buildForensicReportPackageFilename({
          caseNumber: report.case_info.case_number || props.caseNumber,
          reportNumber: report.metadata.report_number,
          title: report.metadata.title,
        }) : joinPath(props.exportsPath || "", `${report.metadata.report_number.replace(/[\\/]/g, "_")}.${extension}`),
        filters: [{ name: portable ? "Standard Report Package" : format!.name, extensions: [extension] }],
      });
      if (!path) return;
      requireCurrent();
      if (!path.toLowerCase().endsWith("." + extension.toLowerCase())) {
        throw new Error(`The selected output requires a .${extension} filename.`);
      }
      if (report.coc_items?.length) {
        await persistCocItemsToDb(report.coc_items, report.examiner.name, reportScope);
        custodySaved = true;
        requireCurrent();
        const ids = new Set(report.coc_items.map(item => item.id));
        state.setCocItems(items => items.map(item => ids.has(item.id) ? { ...item, saved: true } : item));
      }
      // Keep revision-only content (including disabled sections) out of the
      // renderer. Attach it separately to the acknowledged database row.
      const pending: ProjectReportRecord = {
        ...history, output_path: path, generated_at: nowISO(), status: "pending",
        included_items: report.evidence_items.map(item => item.evidence_id),
      };
      const destination = {
        outputPath: path, reportScope,
        reportIntent: reportScope ? reportHistoryRow(pending) : undefined,
      };
      const outputPath = reportPackage
        ? await invoke<string>("write_report_package", { ...destination, content: JSON.stringify(reportPackage, null, 2) })
        : await invoke<string>("generate_report", { ...destination, format: selected, report: nativeReport(report) });
      if (!outputPath || outputPath !== path) throw new Error("The writer did not confirm the chosen output path.");
      exported = true;
      requireCurrent();
      const record: ProjectReportRecord = { ...pending, status: "completed", config };
      await dbSync.insertReport(record, reportScope);
      requireCurrent();
      props.onGenerated?.(outputPath, portable ? "json package" : selected, record);
      if (!portable && current()) props.onClose();
    } catch (e) {
      log.error("Export failed:", e);
      const prefix = exported ? "The file was written, but report tracking failed. "
        : custodySaved ? "Custody records were saved. Report export failed. " : "";
      state.setExportError(prefix + String(e));
      if (history && !exported && current()) {
        try {
          await dbSync.insertReport({
            ...history, generated_at: nowISO(), status: "failed", error: String(e),
          }, reportScope);
        } catch (trackingError) {
          log.error("Failed to record report error:", trackingError);
          if (current()) state.setExportError(prefix + String(e) + " Could not record the failure in project history.");
        }
      }
    } finally {
      state.setExporting(false);
    }
  }

  // ==========================================================================
  // REPORT BUILDING
  // ==========================================================================

  const buildReport = (): ForensicReport => {
    const enabled = state.enabledSections();
    const base = buildForensicReport({
      metadata: () => ({
        ...state.metadata(), generated_at: nowISO(),
        generated_by: state.examiner().name ? `${state.examiner().name} via CORE-FFX` : "CORE-FFX",
      }),
      caseInfo: state.caseInfo,
      examiner: state.examiner,
      executiveSummary: enabled.executiveSummary ? state.executiveSummary : () => "",
      scope: enabled.scope ? state.scope : () => "",
      methodology: enabled.methodology ? state.methodology : () => "",
      conclusions: enabled.conclusions ? state.conclusions : () => "",
      findings: state.findings,
      chainOfCustody: enabled.chainOfCustody ? state.chainOfCustody : () => [],
      groupedEvidence: state.groupedEvidence,
      evidenceAnnotations: state.evidenceAnnotations,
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
      unavailable: props.unavailable,
      projectTimeline: state.projectTimeline,
      appendicesEnabled: enabled.appendices,
      projectDbEvidence: state.projectDbEvidence,
    });

    // Attach report type and type-specific data
    base.report_type = state.reportType();
    const rt = state.reportType();
    if (rt === "chain_of_custody") {
      const sourceFor = reportSources(state.groupedEvidence());
      base.coc_items = state.cocItems().filter(item => item.status !== "voided").map(item => {
        // The physical tag belongs to the custody ledger. Link the image
        // separately when the source or a legacy path identifies it.
        const source = (item.source && sourceFor(item.source)) || sourceFor(item.evidence_id);
        return { ...item, source_evidence_id: source };
      });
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
      const range = (dates: (string | undefined | null)[]) => orderTimeline(
        dates.flatMap(timestamp => timestamp ? [{ timestamp }] : []),
      ).dateRange;
      const first = range(sessions.map(s => s.started_at))?.[0];
      const last = range(sessions.map(s => s.ended_at))?.[1];
      if (!state.caseInfo().exam_start_date && first) caseUpdates.exam_start_date = first.slice(0, 10);
      if (!state.caseInfo().exam_end_date && last) caseUpdates.exam_end_date = last.slice(0, 10);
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
    if (!current()) return;
    try {
      const projectDbEvidence = await extractReportEvidenceFromProjectDb(reportScope);
      if (!current()) return;
      state.setProjectDbEvidence(projectDbEvidence);
      log.info("Loaded project DB engine evidence for report appendices", {
        hashRecords: projectDbEvidence.hashRecords.length,
        artifacts: projectDbEvidence.artifacts.length,
        sourceAnalyses: projectDbEvidence.sourceAnalyses.length,
      });
    } catch (e) {
      if (!current()) return;
      log.warn("Could not load project DB engine evidence for report appendices:", e);
      state.setProjectDbEvidence(null);
    }
  });

  // ==========================================================================
  // LIFECYCLE: LOAD OUTPUT FORMATS
  // ==========================================================================

  onMount(async () => {
    try {
      const formats = await invoke<OutputFormat[]>("get_output_formats");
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
    if (!current()) return;
    const caseNum = state.caseInfo().case_number || undefined;
    try {
      const dbCocItems = await loadCocItemsFromDb(caseNum, reportScope);
      if (!current()) return;
      custodyLoadError = undefined;
      if (!props.revision && dbCocItems.length > 0) {
        state.setCocItems(items => [...dbCocItems, ...items]);
        log.info(`Loaded ${dbCocItems.length} COC items from .ffxdb`);
      }
    } catch (e) {
      if (!current()) return;
      custodyLoadError = `Could not load custody records. Reopen the wizard to retry. ${String(e)}`;
      if (state.reportType() === "chain_of_custody") state.setExportError(custodyLoadError);
      log.warn("Could not load COC items from DB:", e);
    }
  });

  // ==========================================================================
  // RETURN ACTIONS
  // ==========================================================================

  return {
    requireReportScope: requireCurrent,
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
