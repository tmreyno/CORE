# Frontend feature map

Paths in this table start at [src/features](../../src/features). A module can
expose more than one entry point. Import the narrowest public module needed.
This keeps a call to a data API from loading the entire viewer or wizard.

| Owner | Entry point or unit of work |
| --- | --- |
| acquisition | `components/AcquireDashboard.tsx` coordinates SelectionPhase, ProcessPhase and TaskCard. `hooks/useAcquisitionRunner.ts` runs jobs |
| activity | `components/activity/ActivityPanel.tsx` and `hooks/useActivityManager.ts` |
| analysis | `components/SystemIdentitySummaryPanel.tsx` |
| bookmarks | `components/bookmarks/index.ts` and entry targets |
| chain-of-custody | `index.ts` exposes conversion, awaited persistence and collection exports |
| collections | `components/EvidenceCollectionPanel.tsx` and linked data |
| deduplication | `components/dedup` and `api/dedup.ts` |
| discovery | `discovery.ts` |
| documents | `components/CaseDocumentsPanel.tsx` |
| evidence | `components/EvidenceTree.tsx`, `model/evidenceSourceInput.ts` and `hooks/useFileManager.ts` |
| examination | `components/ExaminationView.tsx` routes artifacts, email and PDF pages. `components/navigation.ts` handles navigation and `api/` contains the three native interfaces |
| export | `components/ExportPanel.tsx`, `hooks/useExportState.ts` and format-specific APIs |
| hashing | `hooks/useHashManager.ts`, `hashBatch.ts` and `hashResults.ts` under hooks |
| integrity | `integrity.ts` owns the review state. `components/IntegrityWorkspace.tsx` and `components/AcquisitionCheck.tsx` share it. `api/native.ts` reads the segment inventory |
| notes | `components/notes/index.ts` |
| onboarding | `components/Onboarding.tsx` and `components/HelpPanel.tsx` |
| processed | `components/ProcessedDatabasePanel.tsx` and `hooks/useProcessedDatabases.ts` |
| projects | `state/index.ts` composes the case lifecycle. `state/projectOpen.ts`, `projectSave.ts` and `projectSerialization.ts` handle file operations. Database adapters live in `api` |
| reporting | `components/report` hosts the wizard. `api/index.ts` exposes report generation and appendices |
| search | `index.ts` for the panel, `api/search.ts` for headless queries, `api/recognizedPages.ts` for recognized PDF text |
| settings | `components/settings`, `components/preferences.ts` and `hooks/useTheme.ts` |
| tags | `useTagManager.ts` maintains project tag definitions |
| timeline | `timelineOrder.ts`, `timelineExport.ts` and `hooks/useActivityTimeline.ts` |
| triage | `api/triage.ts` |
| verification | `index.ts` contains pure comparison rules for stored hashes and history |
| viewers | `components/container-viewer/lazyViewers.ts` and viewer-specific folders |
| workspace | `components/layout`, `components/investigation` and pane hooks |

## Operations that can outlive a window or case

- [Menu actions](../../src/app/hooks/useMenuActions.ts) listen on the
  current WebView. Dispose the listener even if registration completes
  after the component unmounts.
- [The search panel](../../src/features/search/components/SearchPanelComponent.tsx)
  tracks the project, path and session. [The index hook](../../src/features/search/hooks/useSearchIndex.ts)
  filters progress so an older job cannot update the new case.
- [PDF loading](../../src/features/viewers/components/pdf/pdfHelpers.ts)
  uses bounded range requests for larger documents. Keep abort handling,
  byte counts and offset checks when adding a new source type.
- [Project database synchronization](../../src/features/projects/api/useProjectDbSync.ts)
  defines `ReportProjectScope`. Pass the originating scope through report
  persistence and custody actions.

## Saving and recovering a review

[Workspace state](../../src/app/layout/useWorkspace.ts) owns the integrity
review for the current session. A restored diagnostic can be displayed
immediately. Opening a source requires a fresh live check. A late completion
must stay with its original owner even when a new case uses the same path.

[Project saves](../../src/features/projects/state/projectSave.ts) identify
each saved snapshot. [Annotation recovery](../../src/features/projects/api/annotationRecovery.ts)
matches bookmarks, notes, tags and deletions to that snapshot. For reports,
[the shared row converter](../../src/features/reporting/api/history.ts)
keeps publication and the project's history acknowledgment consistent.

## Adding a feature

1. Put the UI, behavior, API and tests together. Reuse the existing
   [shared controls](../../src/shared/components) and [shared hooks](../../src/shared/hooks).
   Create only the directories the feature uses.
2. Prefer relative imports within a module and `@/` across owners.
   [TypeScript](../../tsconfig.json), [Vite](../../vite.config.ts) and
   [Vitest](../../vitest.config.ts) resolve the same source root.
3. Expose a small public interface. Import lazy components directly from their
   leaf modules. The existing `src/components/index.ts`, `src/hooks/index.ts`
   and `src/api/index.ts` retain aggregate exports for existing consumers.
4. Reuse [typed command groups](../../src/api/commands.ts) for shared operations.
   Use a feature's `api` for window requests and the [bridge](../../src/infrastructure/tauri/invoke.ts)
   for transport. Keep browser fallbacks and error handling explicit. Preserve
   the distinction between a missing key, a null value and an empty string.
5. Test a normal operation plus cancellation, project switching or failure as
   appropriate. Include a browser test if the operation requires native support.

The timeline and comparison commands have a legacy
[project payload](../../src/types/timelineProject.ts). It differs from the
[saved project](../../src/types/project.ts), including its version field.
