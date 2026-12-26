# CORE-FFX Components

See the [current source map](../../docs/architecture/FRONTEND.md) for feature locations and ownership.

SolidJS UI components for CORE-FFX.

## Directory structure

- [App layout](../app/layout) assembles the window, dialogs and navigation.
- [Features](../features) own the workflow components in the catalog below.
  For instance, [search](../features/search/components) keeps its filters,
  results, index controls and panel tests together.
- [Shared components](../shared/components) include controls, icons, tree
  primitives, toasts, dialogs and accessibility helpers.
- [Existing aggregate exports](index.ts) remain available to callers.

## Component Categories

### Navigation

- `TabBar` - Tab and view mode controls
- `TreePanel` - UFED associated file tree
- `EvidenceTree` - Unified evidence tree (AD1, E01, Archives, UFED)
- `Breadcrumb` - Navigation breadcrumb trail

### Evidence List

- \`FilePanel\` - Evidence file list panel
- \`FileRow\` - Individual file row component

### Viewers

- \`DetailPanel\` - Tabbed detail panel for active files
- \`HexViewer\` - Hex dump viewer with highlighting
- \`TextViewer\` - Plain text viewer
- \`DocumentViewer\` - Universal document viewer
- \`ImageViewer\` - Image viewer with EXIF support
- \`PdfViewer\` - PDF viewer
- \`SpreadsheetViewer\` - Spreadsheet viewer
- \`ContainerEntryViewer\` - Internal container entries (AD1)

### Metadata

- \`MetadataPanel\` - Parsed metadata / hex navigation
- \`DetailPanelContent\` - Container info rendering
- \`HashBadge\` - Hash verification badge

### Project & Reports

- \`ProjectSetupWizard\` - Project setup wizard
- \`ConfigureLocationsStep\` - Wizard step: project locations + Case Identification (case number, case name)
- \`ProjectTemplateSelector\` - Project template selector
- \`RecentProjectsList\` - Recent projects list
- \`ReportWizard\` - Report generation wizard
- `EvidenceCollectionPanel` - Tab-based on-site evidence collection form (schema-driven, independent of Report Wizard)
- `EvidenceCollectionListPanel` - Browse/list all evidence collections
- `LinkedDataTree` - Reusable tree showing collection↔COC↔evidence file relationships
- `LinkedDataPanel` - Right-panel wrapper with Linked Data & Summary tabs

### Acquire Workflows

- `AcquireLayout` - Acquire edition view router for dashboard, identify, export, browse, verify, collection, and triage
- `AcquireDashboard` - Top-level 4-phase workflow dashboard for field use, now acting as the launcher rather than embedding the full Identify workflow
- `AcquireIdentifyView` - Dedicated identify-system workflow that captures system stats, drive metadata, and the evidence item folder, then exposes a clear continue-to-collection handoff inside the same screen
- `AcquireCollectionView` - Dedicated Acquire collection workflow wrapper with shared shell chrome and optional system-info side panel; can open a specific saved collection in review or edit mode
- `AcquireProcessShell` - Shared process-view wrapper for consistent back navigation, title chrome, and header actions
- `AcquireExportView` - Acquire/export shell that wraps `ExportPanelComponent` with lightweight header chrome
- `AcquireVerifyView` - Verification flow with minimal header chrome and flat process body
- `AcquireTriageView` - Standalone quick triage flow with profile selection, live progress, and result summary
- `MemoryMode` - Live RAM capture mode rendered inside the Acquire/export process shell
- `TriageMode` - Embedded triage mode rendered inside the Acquire/export process shell
- `PhysicalImageMode` - Physical imaging options with lightweight forensic callouts
- `LogicalImageMode` - L01 logical imaging options with lightweight forensic callouts

### Merge

- `MergeProjectsWizard` - Multi-step merge wizard (dual-mode: standard merge + merge-into-open)
- `DataCategorySelector` - 2-column checkbox grid for toggling 12 merge data categories
- `ProjectSummaryCard` - Expandable per-project detail sections with per-item inclusion checkboxes
- `SelectStep` - Step 1: file picker with pinned current project support
- `CollectionReconciliation` - Conflict detection and side-by-side reconciliation UI

### Import

- `ImportAcquisitionsWizard` - 3-step modal wizard for scanning and importing acquisitions from companion files

### Export & Acquisition

- `ExportPanelComponent` - Unified acquire & export panel shared by both editions (8 modes: physical/logical/aff4/native/tools/memory/triage)
- `ExportHeader` - Mode tab selector ("Acquire & Export" header with mode buttons)
- `ExportSourceSection` - Source file/folder picker with destination selector and inline drive tree
- `ExportFooter` - Start/cancel buttons with mode-aware labels and validation
- `DriveTreeBrowser` - Inline drive/volume browser with lazy-loaded directory trees, 15-second auto-refresh for hot-plug detection, and right-click context menu for acquisition mode selection
- `ExportPanel` - Orchestrator that manages export state, format conversion, and IPC
- `DriveSelector` - Modal picker for system drives with read-only mount toggle and system disk warnings
- `SplitSizeSelector` - Shared split/segment size dropdown (9 presets from 100 MB to 25 GB + Custom)
- `CaseMetadataSection` - Collapsible case info inputs (case number, evidence number, examiner, description, notes)
- `PhysicalImageMode` - E01/Raw physical image creation with format toggle, compression, and hash selection
- `LogicalImageMode` - L01 logical evidence creation UI
- `Aff4ImageMode` - AFF4 forensic container creation (compression + multi-select hash + case metadata)
- `NativeExportMode` - 7z archive / file copy export with forensic presets (Standard, Court, Transfer, Long-term)
- `ToolsMode` - Archive test/repair/validate utility UI
- `MemoryMode` - Live RAM capture UI (system info, options, progress, results)
- `TriageMode` - Triage mode (profile selection, category toggles, secrets scan, results)

### Drive Source Panel

- `DriveSourcePanel` - Left sidebar drive/volume browser with live bidirectional sync to the Export Panel. Checking/unchecking items instantly adds/removes them from the export source list.

### Settings Tabs

- `SettingsPanel` - Application settings panel with 10 tabs
- `AppearanceTab` - Theme, accent color, layout, sidebar position, font size slider
- `BehaviorTab` - Confirmations, auto-save, auto-hash, logging level
- `DefaultsTab` - Hash algorithm, acquisition format/compression/segment, export format, view mode, sort order, date format
- `PerformanceTab` - Loading thresholds, concurrent operations, worker threads, memory/cache, index content toggle
- `WorkspaceModeTab` - Workspace preset grid (7 presets) + per-module toggle list (6 modules)
- `UserProfilesTab` - Full CRUD for examiner/user profiles (name, title, organization, certifications, logo)

### Notes

- `NotesPanel` - Notes list with search, filter by target type, create/edit/remove
- `NoteItem` - Individual note display row with priority colors and tags
- `NoteEditDialog` - Create/edit modal with title, content textarea, priority selector, comma-separated tags

### Search

- `SearchPanel` - Global search panel with Tantivy full-text search + in-memory fallback
- `SearchFilters` - Search filters with "Search contents" toggle for content vs. filename search
- `SearchResultItem` - Result item with content snippets and `<mark>` highlighting

### Viewer Metadata

- `shared.tsx` - Shared right-panel primitives: `CollapsibleGroup`, `MetadataRow`, `OptionalMetadataRow`, `SectionHeader`, `SummaryRow`, `StatusBadge`
- `FileInfoTab` - File info tab with case metadata section
- `*Section.tsx` - 10 viewer metadata section files for different content types
- `SystemInfoPanel` - Right-panel system info display (system identity, CPU, memory, drives, network interfaces)

### Tree Primitives

- `ExpandIcon` - Expand/collapse chevron for tree nodes
- `TreeIcon` - File/folder icon resolver for tree items
- `constants.ts` - `TREE_ROW_BASE_CLASSES`, `TREE_ROW_SELECTED_CLASSES`, `getTreeIndent()` shared constants

### UI Primitives

- `Toggle` - Toggle switch component
- `Slider` - Range slider component
- `LoadingOverlay` - Small toast-style loading indicator (bottom-right, auto-dismiss)

### Updates

- `UpdateModal` - CORE-FFX config wrapper over the shared updater modal and hook, with bundled release notes from `docs/releases`

### Help

- `HelpPanel` - Comprehensive in-app documentation system (15 searchable sections, opens as center-pane tab)

### Acquire Layout Rule

Acquire process views already sit inside the Acquire layout shell. `AcquireExportView`, `AcquireVerifyView`, `AcquireTriageView`, and the export modes rendered inside them should use Tailwind utility classes and standard `index.css` component classes (e.g., `.callout`, `.card`, `.btn`) rather than reintroducing nested desktop-style `card`, `info-card`, or toolbar framing around each step.

Use `AcquireProcessShell` as the shared wrapper for those views so the back affordance, section label, and right-aligned status/actions stay consistent before adding view-specific body content.

In the Acquire routed export flow, `ExportPanelComponent` should hide its own triage tab because triage is exposed as a dedicated `AcquireTriageView` route.

### Activity & Progress

- `ActivityPanel` - Activity timeline panel
- `SimpleActivityPanel` - Compact activity panel
- `ActivityCard` - Individual activity card with EMA-smoothed progress tracking via `createProgressTracker()` (throughput, smoothed ETA, time remaining)

### Status & Feedback

- \`StatusBar\` - Status bar with system stats, progress items, quick actions
- \`ProgressModal\` - Global progress modal
- \`ProjectCloseModal\` - Step-by-step project close status modal for save/drain/checkpoint/close
- \`Toast\` - Toast notification system
- \`Skeleton\` - Loading skeleton components

### UI Enhancement

- \`ErrorBoundary\` - Error boundary with fallback UI
- \`Tooltip\` - Custom styled tooltips
- \`Transition\` - Animation transitions (Fade, SlideUp, Collapse)
- \`ThemeSwitcher\` - Light/dark theme toggle
- \`EmptyState\` - Empty state placeholders
- \`DragDrop\` - Drag and drop file upload zone

### Commands & Shortcuts

- \`CommandPalette\` - Global command palette (Cmd+K)
- \`KeyboardShortcutsModal\` - Keyboard shortcuts reference modal
- \`QuickActionsBar\` - Quick actions toolbar

### Settings & Configuration

- `SettingsPanel` - Application settings panel (10 tabs: Workspace Mode, Appearance, Behavior, Defaults, Performance, Reports, Keyboard Shortcuts, Users & Profiles, About)
- `WorkspaceModeSelector` - Toolbar dropdown for quick workspace mode switching
- `SearchPanel` - Global search panel
- `Onboarding` - First-run onboarding wizard
- `BookmarksPanel` - Evidence bookmarks panel
- `NotesPanel` - Notes list with CRUD and priority/tags
- `CaseDocumentsPanel` - Case documents panel
- `UserConfirmModal` - Profile confirmation modal on project open/create

### Filtering

- \`TypeFilterBar\` - Evidence type filter bar
- \`FilterPresetsDropdown\` - Filter preset selector

### Tab Management

- \`CenterPaneTabs\` - Center pane tab management
- \`TabBar\` - Tab and view mode controls

### Context Menus

- \`ContextMenu\` - Right-click context menu system

### Performance

- \`VirtualList\` - Virtualized list rendering for large datasets
- \`PerformancePanel\` - Performance monitoring panel

## Icons

All icons are centralized in \`icons/index.tsx\` using Heroicons outline style from \`solid-icons/hi\`.

### Canonical Feature → Icon Mapping

Each feature uses **one canonical outline icon** everywhere it appears (sidebar, command palette, quick actions, modal headers):

| Feature | Icon Component | QuickActions Key | Context Menu Emoji |
|---------|---------------|------------------|-------------------|
| Evidence Containers | `HiOutlineArchiveBox` | — | — |
| Evidence Collection | `HiOutlineArchiveBoxArrowDown` | `evidence` | 📦 |
| Generate Report | `HiOutlineClipboardDocumentList` | `report` | 📝 |
| Open Project | `HiOutlineDocumentCheck` | — | — |
| Compute Hash | `HiOutlineFingerPrint` | `fingerprint` | — |
| Search | `HiOutlineMagnifyingGlass` | `search` | — |
| Export | `HiOutlineArrowUpTray` | `export` | 📤 |
| Verify | `HiOutlineCheckBadge` | `verify` | — |
| Settings | `HiOutlineCog6Tooth` | `settings` | ⚙️ |
| Bookmarks | `HiOutlineBookmark` | `bookmark` | 📑 |
| Activity Timeline | `HiOutlineClock` | — | — |
| Case Documents | `HiOutlineClipboardDocumentList` | — | — |
| Processed DBs | `HiOutlineChartBar` | `chart` | — |
| Command Palette | `HiOutlineCommandLine` | — | 🔧 |
| Deduplication | `HiOutlineDocumentDuplicate` | `duplicate` | — |
| Performance | `HiOutlineBolt` | `bolt` | — |
| Lock/Encryption | `HiOutlineLockClosed` | — | — |

**Rules:**
- All icon imports go through `src/shared/components/icons/index.tsx` — never import directly from `solid-icons/hi`
- Only `HiOutline*` variants are used — no `HiSolid*` or `HiMini*`
- Context menus use emoji strings (ContextMenuItem.icon is `string`)
- Modal headers, sidebar buttons, command palette, and QuickActionsBar use JSX icon components

## Styling

Components rely on global styles in `src/App.css` and `src/index.css`.

Acquire-specific views use Tailwind utility classes and standard `index.css` component classes. Acquire layout/shell styles live in `acquire/acquire.css`.

### Theme Support

The app supports light and dark themes:

- Dark theme (default)
- Light theme via \`[data-theme="light"]\` on \`<html>\`
- System preference detection via \`prefers-color-scheme\`

## Conventions

- SolidJS reactive patterns (\`createSignal\`, \`createMemo\`, \`createEffect\`)
- Typed props and exports
- Small, composable components
- Accessibility: ARIA attributes, keyboard navigation, focus management
- Consistent icon usage from centralized \`icons/index.tsx\`
