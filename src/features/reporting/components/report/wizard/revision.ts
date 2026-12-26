import type { WizardState } from "./useWizardState";
import { REPORT_TYPES } from "../constants";

// Signatures and approvals must be collected again for revised documents.
export function snapshot(state: WizardState) {
  return {
    selectedEvidence: [...state.selectedEvidence()],
    evidenceAnnotations: [...state.evidenceAnnotations()],
    reportType: state.reportType(),
    selectedPreset: state.selectedPreset(),
    caseInfo: state.caseInfo(),
    examiner: state.examiner(),
    metadata: state.metadata(),
    chainOfCustody: state.chainOfCustody(),
    findings: state.findings(),
    executiveSummary: state.executiveSummary(),
    scope: state.scope(),
    methodology: state.methodology(),
    conclusions: state.conclusions(),
    enabledSections: state.enabledSections(),
    selectedFormat: state.selectedFormat(),
    cocItems: state.cocItems(),
    iarSummary: state.iarSummary(),
    iarEntries: state.iarEntries(),
    userActivityData: state.userActivityData(),
    timelineReportData: state.timelineReportData(),
  };
}
export type Revision = ReturnType<typeof snapshot>;

// Project DB configuration has bounded depth, field length and total size.
// Store an all-or-nothing snapshot. Never restore partial findings.
export function revisionConfig(state: WizardState) {
  const json = JSON.stringify(snapshot(state));
  // Large reports stay in the project manifest. Only send a reference
  // marker through the bounded database configuration channel.
  if (json.length > 4 * 1024 * 1024) return { revisionUnavailable: true };
  const chunks = json.match(/[\s\S]{1,3000}/gu);
  const config = { revision: 1, chunks };
  return JSON.stringify(config).length < 65000
    ? config
    : { ...config, projectOnly: true };
}

export function readRevision(
  config?: string | Record<string, unknown>,
): Revision | undefined {
  try {
    const saved = typeof config === "string" ? JSON.parse(config) : config;
    if (saved?.revision !== 1 || !Array.isArray(saved.chunks)) return;
    const data = JSON.parse(saved.chunks.join(""));
    if (
      !REPORT_TYPES.some((type) => type.value === data.reportType) ||
      !Array.isArray(data.selectedEvidence) ||
      (data.evidenceAnnotations != null && (!Array.isArray(data.evidenceAnnotations) ||
        !data.evidenceAnnotations.every((entry: unknown) => Array.isArray(entry) &&
          typeof entry[0] === "string" && entry[1] && typeof entry[1] === "object"))) ||
      !Array.isArray(data.findings) ||
      !data.metadata?.report_number ||
      !data.caseInfo ||
      !data.examiner
    )
      return;
    return data;
  } catch {
    return;
  }
}

export function restoreRevision(state: WizardState, data: Revision) {
  state.setSelectedEvidence(new Set(data.selectedEvidence));
  state.setEvidenceAnnotations(new Map(data.evidenceAnnotations ?? []));
  state.setReportType(data.reportType);
  state.setSelectedPreset(data.selectedPreset);
  state.setCaseInfo(data.caseInfo);
  state.setExaminer(data.examiner);
  state.setChainOfCustody(data.chainOfCustody);
  state.setFindings(data.findings);
  state.setExecutiveSummary(data.executiveSummary);
  state.setScope(data.scope);
  state.setMethodology(data.methodology);
  state.setConclusions(data.conclusions);
  state.setEnabledSections(data.enabledSections);
  state.setSelectedFormat(data.selectedFormat);
  state.setCocItems(data.cocItems);
  state.setIarSummary(data.iarSummary);
  state.setIarEntries(data.iarEntries);
  state.setUserActivityData(data.userActivityData);
  state.setTimelineReportData(data.timelineReportData);
  state.setMetadata({
    ...data.metadata,
    generated_at: new Date().toISOString(),
    report_number: data.metadata.report_number + "-rev",
    version: data.metadata.version + ".1",
  });
}
