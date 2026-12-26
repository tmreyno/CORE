// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

// Re-export container utility functions
export { getContainerIconColor, getContainerIconType } from "../shared/components/ui/constants";

// Re-export components
export { Toolbar } from "../features/workspace/components/Toolbar";
export { StatusBar } from "../features/workspace/components/StatusBar";
export type { ProgressItem, QuickAction, AutoSaveStatus } from "../features/workspace/components/StatusBar";
export { FilePanel } from "../features/evidence/components/FilePanel";
export { FileRow } from "../features/evidence/components/FileRow";
export { DetailPanel } from "../features/viewers/components/DetailPanel";
export { DetailPanelContent } from "../features/viewers/components/DetailPanelContent";
export { TabBar } from "../features/workspace/components/TabBar";
export type { OpenTab, TabViewMode } from "../features/workspace/components/TabBar";
export { TreePanel } from "../features/evidence/components/TreePanel";

// === Tree Components ===
// Tree primitives and shared components
export { 
  TreeRow,
  TreeIcon,
  ExpandIcon,
  TreeEmptyState,
  TreeLoadingState,
  TreeErrorState,
  ContainerHeader,
  type TreeRowProps,
  type TreeIconProps,
  type TreeEmptyStateProps,
  type TreeErrorStateProps,
  type ContainerHeaderProps,
  type TreeNodeState,
  type TreeItemData,
} from "../shared/components/tree";

// Main tree components
export { EvidenceTree, type SelectedEntry } from "../features/evidence/components/EvidenceTree";
export type { TreeExpansionState } from "../features/evidence/components/EvidenceTree/types";

// Type filter component (shared by EvidenceTree and FilePanel)
export { TypeFilterBar, type TypeFilterBarProps } from "../features/evidence/components/TypeFilterBar";

export { ContainerEntryViewer, type EntryViewMode } from "../features/viewers/components/ContainerEntryViewer";
export { ProgressModal } from "../shared/components/ProgressModal";
export { HexViewer } from "../features/viewers/components/HexViewer";
// Viewer types are now in types.ts but re-exported from HexViewer for backward compatibility
export type { ParsedMetadata, FileTypeInfo, HeaderRegion, MetadataField } from "../types";
export { MetadataPanel } from "../features/viewers/components/MetadataPanel";
export { ViewerMetadataPanel, type ViewerMetadataPanelProps } from "../features/viewers/components/ViewerMetadataPanel";
export { TextViewer } from "../features/viewers/components/TextViewer";

// Unified Center Pane (new unified tab interface)
export { CenterPane, type CenterPaneProps, type CenterTab, type CenterTabType, type CenterPaneViewMode } from "../features/workspace/components/layout";

// Case Documents Panel (COC forms, intake forms, etc.)
export { CaseDocumentsPanel, type CaseDocumentsPanelProps } from "../features/documents/components/CaseDocumentsPanel";

// Project Dashboard
export { ProjectDashboard, type ProjectDashboardProps } from "../features/projects/components/ProjectDashboard";

// Hash display components
export { 
  HashBadge, 
  HashVerificationIndicator,
  getHashState,
  hasVerifiedMatch,
  getStoredHashCount,
  getTotalHashCount,
  isHashing,
  isCompleting,
  formatChunks,
  type HashState,
  type HashBadgeProps,
} from "../features/hashing/components/HashBadge";

// Report components (ReportWizard is lazy-loaded in App.tsx)
export type { ForensicReport as ReportData, OutputFormat as ReportFormat } from "../features/reporting/components/report";

// Project Setup
export { ProjectSetupWizard } from "../features/projects/components/ProjectSetupWizard";
export type { ProjectLocations } from "../features/projects/components/ProjectSetupWizard";

// UI Enhancement Components
export { ToastProvider, useToast } from "../shared/components/Toast";
export type { Toast, ToastType } from "../shared/components/Toast";

export { ErrorBoundary, CompactErrorBoundary } from "../shared/components/ErrorBoundary";

export { Tooltip } from "../shared/components/Tooltip";
export type { TooltipPosition } from "../shared/components/Tooltip";

export { ThemeSwitcher } from "../features/settings/components/ThemeSwitcher";

// New UI/UX Components
export { CommandPalette, createCommandPalette } from "../features/workspace/components/CommandPalette";
export type { CommandAction } from "../features/workspace/components/CommandPalette";

export { ContextMenu, createContextMenu } from "../shared/components/ContextMenu";
export type { ContextMenuItem } from "../shared/components/ContextMenu";

export { Breadcrumb, pathToBreadcrumbs } from "../features/evidence/components/Breadcrumb";
export type { BreadcrumbItem } from "../features/evidence/components/Breadcrumb";

export { KeyboardShortcutsModal, DEFAULT_SHORTCUT_GROUPS } from "../features/onboarding/components/KeyboardShortcutsModal";
export type { ShortcutGroup } from "../features/onboarding/components/KeyboardShortcutsModal";

export { 
  EmptyState, 
  NoFilesEmptyState, 
  NoSearchResultsEmptyState, 
  ErrorEmptyState,
  NoDatabasesEmptyState,
  DropZoneEmptyState 
} from "../shared/components/EmptyState";
export type { EmptyStateVariant } from "../shared/components/EmptyState";

// Recent Projects
export { RecentProjectsList } from "../features/projects/components/RecentProjectsList";
export type { RecentProjectsListProps } from "../features/projects/components/RecentProjectsList";

// Project Templates
export { ProjectTemplateSelector } from "../features/projects/components/ProjectTemplateSelector";
export type { ProjectTemplateSelectorProps, TemplateSummary, TemplateCategory } from "../features/projects/components/ProjectTemplateSelector";

// Drag & Drop
export { DropZone, useDragDrop } from "../shared/components/DragDrop";
export type { DropZoneProps, DragDropOptions, DragDropState } from "../shared/components/DragDrop";

// Settings/Preferences (SettingsPanel component is lazy-loaded in App.tsx)
export { createPreferences, DEFAULT_PREFERENCES, getPreference, getLastPath, setLastPath, getRecentProjects, addRecentProject, removeRecentProject, clearRecentProjects } from "../features/settings/components/preferences";
export type { AppPreferences, Theme, TreeDensity, HashAlgorithm, RecentProject } from "../features/settings/components/preferences";
export type { SettingsPanelProps } from "../features/settings/components/SettingsPanel";

// Search/Filter Panel
export { SearchPanel, useSearch } from "../features/search/SearchPanel";
export type { SearchFilter, SearchResult, SavedSearch, SearchPanelProps } from "../features/search/SearchPanel";

// Bookmarks Panel
export { BookmarksPanel } from "../features/bookmarks/components/BookmarksPanel";
export type { BookmarksPanelProps } from "../features/bookmarks/components/BookmarksPanel";

// Filter Presets Dropdown
export { FilterPresetsDropdown } from "../features/evidence/components/FilterPresetsDropdown";
export type { FilterPresetsDropdownProps, QuickFilter } from "../features/evidence/components/FilterPresetsDropdown";

// Quick Actions Bar
export { QuickActionsBar } from "../features/workspace/components/QuickActionsBar";
export type { QuickActionsBarProps } from "../features/workspace/components/QuickActionsBar";

// Onboarding/Help System
export { 
  useTour,
  TourOverlay,
  Tooltip as OnboardingTooltip,
  HelpButton,
  WelcomeModal,
  DEFAULT_TOUR_STEPS
} from "../features/onboarding/components/Onboarding";
export type { TourStep, TooltipConfig, TourOverlayProps, RecentProjectInfo, WelcomeModalProps } from "../features/onboarding/components/Onboarding";

// Virtualization Components
export { VirtualList, VirtualTree, flattenTree, useVirtualList } from "../shared/components/VirtualList";
export type { VirtualListProps, VirtualTreeProps, UseVirtualListOptions } from "../shared/components/VirtualList";

// Shared UI Components
export {
  Input,
  Textarea,
  Select,
  FormField,
  Card,
  Badge,
  SectionHeader,
  EmptyStateSimple,
  Checkbox,
  Divider,
  inputStyles,
  inputClass,
  inputClassSm,
  cardStyles,
  textStyles,
  badgeStyles,
  buttonStyles,
} from "../shared/components/ui";

// Layout Components
export { 
  Sidebar, 
  AppModals,
  RightPanel,
  LeftPanelContent,
  CollapsiblePanelContent,
  type SidebarProps, 
  type LeftPanelTab,
  type LeftPanelMode,
  type AppModalsProps,
  type TourState,
  type FileContextMenuState,
  type RightPanelProps,
  type LeftPanelContentProps,
  type CollapsiblePanelContentProps,
} from "../features/workspace/components/layout";

// Project Management Components
export { ProfileSelector } from "../features/projects/components/project/ProfileSelector";
export { TemplateGallery } from "../features/projects/components/project/TemplateGallery";
export { ActivityHeatmap } from "../features/projects/components/project/ActivityHeatmap";
export { ComparisonView } from "../features/projects/components/project/ComparisonView";

// Export Panel
export { ExportPanel } from "../features/export/components/ExportPanel";
export type { ExportPanelProps, ExportMode } from "../features/export/components/ExportPanel";
export { HelpPanel } from "../features/onboarding/components/HelpPanel";
export { SimpleActivityPanel } from "../features/activity/components/SimpleActivityPanel";

// Icons - Heroicons Outline (re-exports for convenience)
export * from "../shared/components/icons";
