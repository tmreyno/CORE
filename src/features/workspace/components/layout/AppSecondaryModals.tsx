// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * AppSecondaryModals — Lazy-loaded modal/wizard overlays extracted from App.tsx.
 *
 * Contains:
 *  - UserConfirmModal   — Profile confirmation on project open/create
 *  - ReportWizard       — Multi-step report generation wizard
 *  - UpdateModal        — Application update checker
 *  - MergeProjectsWizard — Combine multiple .cffx projects
 *  - RecoveryModal      — Project recovery / auto-save restore
 *
 * Each modal is conditionally rendered with <Show> and lazy-loaded via
 * <Suspense> to minimise the initial bundle size.
 */

import { reportErrors } from "@/features/reporting/components/report/wizard/utils/evidenceUtils";
import { createMemo, Show, lazy, Suspense, type Component, type Accessor, type Setter } from "solid-js";
import type { UserProfile, AppPreferences } from "@/features/settings/components/preferences";
import type { ReportType } from "@/features/reporting/components/report/types";
import type { useFileManager } from "@/features/evidence/hooks/useFileManager";
import type { useHashManager } from "@/features/hashing/hooks/useHashManager";
import type { useProject } from "@/features/projects/hooks/useProject";
import { getBasename } from "@/utils/pathUtils";
import { logger } from "@/utils/logger";
import { isFullEdition } from "@/utils/edition";

const log = logger.scope("AppSecondaryModals");

// Lazy-loaded heavy components (code-split)
const ReportWizard = lazy(() => import("@/features/reporting/components/report/wizard/ReportWizard").then(m => ({ default: m.ReportWizard })));
const UpdateModal = lazy(() => import("@/shared/components/UpdateModal"));
const UserConfirmModal = lazy(() => import("@/features/projects/components/project/UserConfirmModal").then(m => ({ default: m.UserConfirmModal })));

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

export interface AppSecondaryModalsProps {
  /** Data sources — used to derive ReportWizard data bindings */
  fileManager: ReturnType<typeof useFileManager>;
  hashManager: ReturnType<typeof useHashManager>;
  projectManager: ReturnType<typeof useProject>;

  // User Confirm Modal
  showUserConfirmModal: Accessor<boolean>;
  setShowUserConfirmModal: Setter<boolean>;
  userConfirmAction: Accessor<"create" | "open">;
  userConfirmProjectName: Accessor<string>;
  userProfiles: UserProfile[];
  defaultUserProfileId: string;
  onUpdatePreference: <K extends keyof AppPreferences>(key: K, value: AppPreferences[K]) => void;
  setShowSettingsPanel: Setter<boolean>;

  // Report Wizard
  showReportWizard: Accessor<boolean>;
  initialFindings?: import("@/features/reporting/components/report/types").Finding[];
  unavailable?: string[];
  pathCheck?: string;
  setShowReportWizard: Setter<boolean>;
  revision?: import("@/features/reporting/components/report/wizard/revision").Revision;
  onIssued?: (record?: import("@/types/project").ProjectReportRecord) => void;
  onResetRevision?: () => void;
  initialReportType: Accessor<ReportType | undefined>;
  setInitialReportType: Setter<ReportType | undefined>;

  // Update Modal
  showUpdateModal: Accessor<boolean>;
  setShowUpdateModal: Setter<boolean>;

  // Merge Projects Wizard
  showMergeWizard: Accessor<boolean>;
  setShowMergeWizard: Setter<boolean>;
  onLoadProject: (path: string) => void;

  // Import Acquisitions Wizard
  showImportWizard: Accessor<boolean>;
  setShowImportWizard: Setter<boolean>;

  // Recovery Modal
  showRecoveryModal: Accessor<boolean>;
  setShowRecoveryModal: Setter<boolean>;
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

export const AppSecondaryModals: Component<AppSecondaryModalsProps> = (props) => {
  const reportScope = () => {
    const manager = props.projectManager;
    const project = manager.project();
    const projectPath = manager.projectPath();
    const sessionId = manager.currentSessionId();
    const user = manager.currentUser();
    if (!project?.project_id || !projectPath || !sessionId || !user ||
        !project.sessions.some(s => s.session_id === sessionId && s.user === user && !s.ended_at)) return null;
    return { projectId: project.project_id, projectPath, sessionId, user };
  };
  const errors = createMemo(() => props.showReportWizard() && isFullEdition()
    ? reportErrors(props.hashManager.verificationErrors(), props.fileManager.fileStatusMap())
    : undefined);
  return (
    <>
      {/* User Confirm Modal — shown on project create/open */}
      <Suspense fallback={null}>
        <UserConfirmModal
          isOpen={props.showUserConfirmModal()}
          onClose={() => props.setShowUserConfirmModal(false)}
          profiles={props.userProfiles}
          defaultProfileId={props.defaultUserProfileId}
          onConfirm={() => {}}
          onUpdatePreference={props.onUpdatePreference}
          onOpenSettings={() => {
            props.setShowUserConfirmModal(false);
            props.setShowSettingsPanel(true);
          }}
          action={props.userConfirmAction()}
          projectName={props.userConfirmProjectName()}
        />
      </Suspense>

      {/* Report Wizard Modal (full edition only) */}
      <Show when={isFullEdition() && props.showReportWizard()}>
        <Suspense fallback={<div class="modal-overlay"><div class="flex items-center justify-center h-full text-txt-muted text-sm">Loading report wizard…</div></div>}>
          <ReportWizard
            projectScope={reportScope()}
            files={props.fileManager.discoveredFiles()}
            fileInfoMap={props.fileManager.fileInfoMap()}
            fileHashMap={props.hashManager.fileHashMap()}
            fileStatusMap={errors()}
            activityLog={props.projectManager.project()?.activity_log}
            sessions={props.projectManager.project()?.sessions}
            projectName={props.projectManager.projectName() || undefined}
            projectDescription={props.projectManager.project()?.description}
            caseNumber={props.projectManager.caseNumber() || undefined}
            projectExaminer={props.projectManager.project()?.owner_name}
            exportsPath={props.projectManager.projectLocations()?.exports_path || undefined}
            caseName={props.projectManager.caseName() || undefined}
            caseDocumentsCache={props.projectManager.project()?.case_documents_cache?.documents}
            initialFindings={props.initialFindings}
            unavailable={props.unavailable}
            pathCheck={props.pathCheck}
            bookmarks={props.projectManager.project()?.bookmarks}
            notes={props.projectManager.project()?.notes}
            revision={props.revision}
            initialReportType={props.initialReportType()}
            onClose={() => { props.onResetRevision?.(); props.setShowReportWizard(false); props.setInitialReportType(undefined); }}
            onGenerated={(path: string, format: string, record) => {
              if (record) props.projectManager.recordReport(record);
              props.onIssued?.(record);
              log.info(`Report generated: ${path} (${format})`);
              props.fileManager.setOk(`Report saved to ${path}`);
              props.projectManager.logActivity(
                'export',
                'report',
                `Report generated: ${getBasename(path) || path} (${format})`,
                path,
                { format },
              );
            }}
          />
        </Suspense>
      </Show>

      {/* Update Modal */}
      <Show when={props.showUpdateModal()}>
        <Suspense>
          <UpdateModal
            show={props.showUpdateModal()}
            onClose={() => props.setShowUpdateModal(false)}
          />
        </Suspense>
      </Show>

      {/* Merge Projects Wizard (full edition only) */}
      <Show when={isFullEdition() && props.showMergeWizard()}>
        <Suspense>
          {(() => {
            const MergeProjectsWizard = lazy(() => import("@/features/projects/components/MergeProjectsWizard"));
            return (
              <MergeProjectsWizard
                currentProjectPath={props.projectManager.projectPath() || undefined}
                onClose={() => props.setShowMergeWizard(false)}
                onMergeComplete={(cffxPath: string) => {
                  props.setShowMergeWizard(false);
                  props.onLoadProject(cffxPath);
                }}
              />
            );
          })()}
        </Suspense>
      </Show>

      {/* Import Acquisitions Wizard */}
      <Show when={props.showImportWizard()}>
        <Suspense>
          {(() => {
            const ImportAcquisitionsWizard = lazy(() => import("@/features/acquisition/components/import/ImportAcquisitionsWizard"));
            return (
              <ImportAcquisitionsWizard
                onClose={() => props.setShowImportWizard(false)}
                onFileImported={(file) => props.fileManager.addDiscoveredFile(file)}
                onImportComplete={() => props.projectManager.markModified()}
                knownPaths={new Set(props.fileManager.discoveredFiles().map(f => f.path))}
              />
            );
          })()}
        </Suspense>
      </Show>

      {/* Project Recovery Modal */}
      <Show when={props.showRecoveryModal()}>
        <Suspense>
          {(() => {
            const RecoveryModal = lazy(() => import("@/features/projects/components/project/RecoveryModal").then(m => ({ default: m.RecoveryModal })));
            return (
              <RecoveryModal
                isOpen={props.showRecoveryModal()}
                onClose={() => props.setShowRecoveryModal(false)}
                projectPath={props.projectManager.projectPath() || ""}
              />
            );
          })()}
        </Suspense>
      </Show>
    </>
  );
};
