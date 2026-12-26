// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * ProjectSetupWizard — Slim main component.
 *
 * Composes the modal shell (focus trap, escape key), step indicator,
 * step content (delegated to existing wizard/ sub-components), and footer.
 * All state lives in useWizardState.
 */

import { Component, Show, onMount } from "solid-js";
import { makeEventListener } from "@solid-primitives/event-listener";
import { HiOutlineFolder, HiOutlineXMark } from "@/shared/components/icons";
import { useFocusTrap } from "@/shared/hooks/useFocusTrap";
import { logger } from "@/utils/logger";
import { isAcquireEdition } from "@/utils/edition";
import { SelectFolderStep } from "../wizard/SelectFolderStep";
import { ScanningStep } from "../wizard/ScanningStep";
import { ConfigureLocationsStep } from "../wizard/ConfigureLocationsStep";
import { LoadHashesStep } from "../wizard/LoadHashesStep";
import type { ProjectSetupWizardProps } from "./types";
import { useWizardState } from "./useWizardState";
import { WizardStepIndicator } from "./WizardStepIndicator";
import { WizardFooter } from "./WizardFooter";

const log = logger.scope("Wizard");

/**
 * Project Setup Wizard — prompts the user to select evidence and processed
 * database locations after opening a project directory.
 */
export const ProjectSetupWizard: Component<ProjectSetupWizardProps> = (props) => {
  let modalRef: HTMLDivElement | undefined;
  useFocusTrap(
    () => modalRef,
    () => props.isOpen,
  );

  onMount(() => {
    const handleEscape = (e: KeyboardEvent) => {
      if (e.key === "Escape" && props.isOpen) {
        props.onClose();
      }
    };
    makeEventListener(document, "keydown", handleEscape);
  });

  const state = useWizardState(props);

  return (
    <Show when={props.isOpen}>
      <div class="wizard-overlay" onClick={(e) => e.target === e.currentTarget && props.onClose()}>
        <div
          ref={modalRef}
          class="wizard-modal project-setup-modal"
          role="dialog"
          aria-modal="true"
          aria-labelledby="project-wizard-title"
        >
          {/* Header */}
          <div class="wizard-header">
            <h2 id="project-wizard-title" class="flex items-center gap-2">
              <HiOutlineFolder class="w-5 h-5" /> Project Setup
            </h2>
            <button
              class="wizard-close flex items-center justify-center"
              onClick={props.onClose}
              title="Close"
              aria-label="Close project setup"
            >
              <HiOutlineXMark class="w-4 h-4" />
            </button>
          </div>

          {/* Step Indicator */}
          <WizardStepIndicator step={state.step} showHashLoadingStep={state.showHashLoadingStep} />

          {/* Content */}
          <div class="wizard-content">
            <Show when={state.step() === -1}>
              <SelectFolderStep
                error={state.error}
                onBrowse={state.browseProjectRoot}
                onUseFolder={state.useProjectRoot}
                onCreateFromTemplate={(name, examiner) =>
                  state.browseAndCreateTemplate(name, examiner)
                }
                onCreatePreviewProject={state.createBrowserPreviewProject}
              />
            </Show>

            <Show when={state.step() === 0}>
              <ScanningStep scanMessage={state.scanMessage} error={state.error} />
            </Show>

            <Show when={state.step() === 1}>
              <ConfigureLocationsStep
                projectName={state.projectName}
                setProjectName={state.setProjectName}
                ownerName={state.ownerName}
                setOwnerName={state.setOwnerName}
                caseNumber={state.caseNumber}
                setCaseNumber={state.setCaseNumber}
                caseName={state.caseName}
                setCaseName={state.setCaseName}
                evidencePath={state.evidencePath}
                setEvidencePath={state.setEvidencePath}
                evidenceCount={state.evidenceCount}
                evidenceChips={state.evidenceChips}
                suggestedEvidence={state.suggestedEvidence}
                browseEvidence={state.browseEvidence}
                discoverEvidence={state.discoverEvidence}
                processedDbPath={state.processedDbPath}
                setProcessedDbPath={state.setProcessedDbPath}
                databaseCount={state.databaseCount}
                processedChips={state.processedChips}
                suggestedProcessed={state.suggestedProcessed}
                browseProcessed={state.browseProcessed}
                discoverDatabases={state.discoverDatabases}
                caseDocumentsPath={state.caseDocumentsPath}
                setCaseDocumentsPath={state.setCaseDocumentsPath}
                discoveredCaseDocCount={state.discoveredCaseDocCount}
                caseDocsChips={state.caseDocsChips}
                suggestedCaseDocs={state.suggestedCaseDocs}
                browseCaseDocs={state.browseCaseDocs}
                discoverCaseDocuments={state.discoverCaseDocuments}
                loadStoredHashes={state.loadStoredHashes}
                setLoadStoredHashes={state.setLoadStoredHashes}
                onProfileChange={(profileId) => {
                  log.debug(`Profile changed in wizard: ${profileId}`);
                }}
                isAcquireMode={isAcquireEdition()}
              />
            </Show>

            <Show when={state.step() === 2}>
              <LoadHashesStep
                hashLoadingProgress={state.hashLoadingProgress}
                hashProgressPercent={state.hashProgressPercent}
                loadedStoredHashes={state.loadedStoredHashes}
              />
            </Show>
          </div>

          {/* Footer */}
          <Show when={state.step() === 1}>
            <div class="px-4 py-2 text-xs break-all border-t border-border max-h-36 overflow-auto" aria-live="polite">
              <Show when={state.error()}><p class="error-text" role="alert">{state.error()}</p></Show>
              <button class="text-accent mr-3" disabled={state.scanning()} onClick={state.useRecommendedFolders}>Use recommended folders</button>
              <strong>
                <Show when={state.needsEvidenceScan()} fallback={<>{state.evidenceCount()} evidence source{state.evidenceCount() === 1 ? "" : "s"}</>}>
                  {state.scanning() ? "Checking evidence…" : "Evidence folder awaiting scan"}
                </Show>
                <Show when={!isAcquireEdition()}>
                  {" · "}{state.databaseCount()} database{state.databaseCount() === 1 ? "" : "s"}
                </Show>
              </strong>
              <Show when={state.evidenceCount() > 0}>
                <span class="ml-2 text-txt-muted">Each segmented image counts as one source.</span>
              </Show>
              <Show when={props.pendingPaths?.length}>
                <details><summary>Also include dropped images ({props.pendingPaths?.length})</summary>
                  <pre class="max-h-24 overflow-auto">{props.pendingPaths?.join("\n")}</pre>
                </details>
              </Show>
              <div>Evidence — {state.evidencePath()}</div>
              <div>Processed — {state.processedDbPath()}</div>
              <div>Case documents — {state.caseDocumentsPath()}</div>
              <div>Exports — {state.exportsPath() || "Standard project exports folder"}</div>
            </div>
          </Show>
          <WizardFooter
            onBack={() => state.setStep(-1)}
            step={state.step}
            scanning={state.scanning}
            needsEvidenceScan={state.needsEvidenceScan}
            onClose={props.onClose}
            handleSkip={state.handleSkip}
            handleContinue={state.handleContinue}
            cancelHashLoading={state.cancelHashLoading}
          />
        </div>
      </div>
    </Show>
  );
};
