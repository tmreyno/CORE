// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { lazy, Show, Suspense, type Component, type Accessor, type Setter } from "solid-js";
import { CommandPalette } from "../command-palette/CommandPaletteComponent";
import type { CommandAction } from "../command-palette/types";
import { KeyboardShortcutsModal, DEFAULT_SHORTCUT_GROUPS } from "@/features/onboarding/components/KeyboardShortcutsModal";
import { WelcomeModal } from "@/features/onboarding/components/onboarding/WelcomeModal";
import { TourOverlay } from "@/features/onboarding/components/onboarding/TourOverlay";
import { DEFAULT_TOUR_STEPS } from "@/features/onboarding/components/onboarding/defaultTourSteps";
import type { RecentProjectInfo } from "@/features/onboarding/components/onboarding/welcomeTypes";
import { ProjectSetupWizard } from "@/features/projects/components/project-wizard/ProjectSetupWizard";
import type { ProjectLocations } from "@/features/projects/components/project-wizard/types";
import { SearchPanel } from "@/features/search/components/SearchPanelComponent";
import type { SearchPanelProps, SearchResult } from "@/features/search/types";
import { ContextMenu, type ContextMenuItem } from "@/shared/components/ContextMenu";
import { CompactErrorBoundary } from "@/shared/components/ErrorBoundary";
import { isFullEdition } from "@/utils/edition";

// Lazy-loaded heavy components with named exports
const PerformancePanel = lazy(() => import("@/shared/components/PerformancePanel").then(m => ({ default: m.PerformancePanel })));
const SettingsPanel = lazy(() => import("@/features/settings/components/SettingsPanel").then(m => ({ default: m.SettingsPanel })));
const DeduplicationPanel = lazy(() => import("@/features/deduplication/components/dedup/DeduplicationPanel"));

export interface TourState {
  isActive: () => boolean;
  currentStep: () => typeof DEFAULT_TOUR_STEPS[number] | undefined;
  currentStepIndex: () => number;
  progress: () => number;
  isFirstStep: () => boolean;
  isLastStep: () => boolean;
  next: () => void;
  previous: () => void;
  skip: () => void;
  start: () => void;
  hasCompleted: () => boolean;
}

export interface FileContextMenuState {
  items: Accessor<ContextMenuItem[]>;
  position: Accessor<{ x: number; y: number } | null>;
  close: () => void;
}

export interface AppModalsProps {
  // Command Palette
  commandPaletteActions: CommandAction[];
  showCommandPalette: Accessor<boolean>;
  setShowCommandPalette: Setter<boolean>;
  
  // Keyboard Shortcuts Modal
  showShortcutsModal: Accessor<boolean>;
  setShowShortcutsModal: Setter<boolean>;
  
  // Performance Panel
  showPerformancePanel: Accessor<boolean>;
  setShowPerformancePanel: Setter<boolean>;
  
  // Settings Panel
  showSettingsPanel: Accessor<boolean>;
  setShowSettingsPanel: Setter<boolean>;
  preferences: import("@/features/settings/components/preferences").AppPreferences;
  onUpdatePreference: <K extends keyof import("@/features/settings/components/preferences").AppPreferences>(key: K, value: import("@/features/settings/components/preferences").AppPreferences[K]) => void;
  onUpdateShortcut: (action: string, shortcut: string) => void;
  onResetToDefaults: () => void;
  
  // Search Panel
  showSearchPanel: Accessor<boolean>;
  searchIndex?: ReturnType<typeof import("@/features/search/hooks/useSearchIndex").useSearchIndex>;
  setShowSearchPanel: Setter<boolean>;
  onSearch: SearchPanelProps["onSearch"];
  sources?: string[];
  onBookmarkResults?: (results: SearchResult[], query: string) => void;
  onSelectSearchResult: (result: SearchResult) => void;
  /** Pre-filled search query (e.g., from text selection in viewers) */
  searchInitialQuery?: Accessor<string | undefined>;
  searchInitialSource?: Accessor<string | undefined>;
  /** Called after the initial query is consumed by SearchPanel */
  onSearchInitialQueryConsumed?: () => void;
  
  // Deduplication Panel
  showDedupPanel: Accessor<boolean>;
  setShowDedupPanel: Setter<boolean>;
  
  // Context Menus
  fileContextMenu: FileContextMenuState;
  saveContextMenu: FileContextMenuState;
  
  // Welcome Modal
  showWelcomeModal: Accessor<boolean>;
  setShowWelcomeModal: Setter<boolean>;
  /** Callback to create a new project */
  onNewProject?: () => void;
  /** Callback to open an existing project */
  onOpenProject?: () => void;
  /** Recent projects to display in welcome modal */
  recentProjects?: Accessor<RecentProjectInfo[]>;
  /** Callback when a recent project is selected from welcome modal */
  onSelectRecentProject?: (path: string) => void;
  
  // Tour
  tour: TourState;
  
  // Project Setup Wizard
  projectKey?: string;
  resumeSearch?: import("@/features/projects/state/reviewWorkspace").SearchResume;
  registerSearch?: (get: () => import("@/features/projects/state/reviewWorkspace").SearchResume) => void;
  onSearchChange?: SearchPanelProps["onSearchChange"];
  searchSessionId?: SearchPanelProps["sessionId"];
  onSearchExport?: SearchPanelProps["onExportActivity"];
  onCancelSetup?: () => void;
  pendingPaths?: string[];
  showProjectWizard: Accessor<boolean>;
  setShowProjectWizard: Setter<boolean>;
  pendingProjectRoot: Accessor<string | null>;
  setPendingProjectRoot: Setter<string | null>;
  onProjectSetupComplete: (locations: ProjectLocations) => Promise<void>;
}

/**
 * AppModals - Contains all modal and overlay components.
 * This extraction reduces App.tsx size while keeping modals organized.
 */
export const AppModals: Component<AppModalsProps> = (props) => {
  return (
    <>
      {/* Command Palette */}
      <CommandPalette
        actions={props.commandPaletteActions}
        isOpen={props.showCommandPalette()}
        onClose={() => props.setShowCommandPalette(false)}
        placeholder="Search commands..."
      />
      
      {/* Keyboard Shortcuts Modal */}
      <KeyboardShortcutsModal
        isOpen={props.showShortcutsModal()}
        onClose={() => props.setShowShortcutsModal(false)}
        groups={DEFAULT_SHORTCUT_GROUPS}
      />
      
      {/* Performance Panel (dev mode) */}
      <Suspense fallback={null}>
        <CompactErrorBoundary name="PerformancePanel">
          <PerformancePanel
            isOpen={props.showPerformancePanel()}
            onClose={() => props.setShowPerformancePanel(false)}
          />
        </CompactErrorBoundary>
      </Suspense>
      
      {/* Settings Panel */}
      <Suspense fallback={null}>
        <CompactErrorBoundary name="SettingsPanel">
          <SettingsPanel
            isOpen={props.showSettingsPanel()}
            onClose={() => props.setShowSettingsPanel(false)}
            preferences={props.preferences}
            onUpdatePreference={props.onUpdatePreference}
            onUpdateShortcut={props.onUpdateShortcut}
            onResetToDefaults={props.onResetToDefaults}
          />
        </CompactErrorBoundary>
      </Suspense>
      
      {/* Search Panel (full edition only) */}
      <Show when={isFullEdition()}>
        <Show keyed when={props.projectKey || "no-project"}>
        <SearchPanel
          sources={props.sources}
          projectKey={props.projectKey}
          sessionId={props.searchSessionId}
          onExportActivity={props.onSearchExport}
          resumeSearch={props.resumeSearch}
          registerSearch={props.registerSearch}
          onSearchChange={props.onSearchChange}
          onBookmarkResults={props.onBookmarkResults}
          searchIndex={props.searchIndex}
          isOpen={props.showSearchPanel()}
          onClose={() => props.setShowSearchPanel(false)}
          onSearch={props.onSearch}
          onSelectResult={props.onSelectSearchResult}
          placeholder="Search files, bookmarks, notes, and activity..."
          initialQuery={props.searchInitialQuery?.()}
          initialSource={props.searchInitialSource?.()}
          onInitialQueryConsumed={props.onSearchInitialQueryConsumed}
        />
        </Show>
      </Show>
      
      {/* Deduplication Panel (full edition only) */}
      <Show when={isFullEdition()}>
        <Suspense fallback={null}>
          <CompactErrorBoundary name="DeduplicationPanel">
            <DeduplicationPanel
              isOpen={props.showDedupPanel()}
              onClose={() => props.setShowDedupPanel(false)}
            />
          </CompactErrorBoundary>
        </Suspense>
      </Show>
      
      {/* File Context Menu */}
      <ContextMenu
        items={props.fileContextMenu.items()}
        position={props.fileContextMenu.position()}
        onClose={props.fileContextMenu.close}
      />
      
      {/* Save Context Menu */}
      <ContextMenu
        items={props.saveContextMenu.items()}
        position={props.saveContextMenu.position()}
        onClose={props.saveContextMenu.close}
      />
      
      {/* Welcome Modal (first-time users) */}
      <WelcomeModal
        isOpen={props.showWelcomeModal()}
        onClose={() => {
          props.setShowWelcomeModal(false);
          localStorage.setItem("ffx-welcome-seen", "true");
        }}
        onStartTour={() => {
          props.setShowWelcomeModal(false);
          localStorage.setItem("ffx-welcome-seen", "true");
          props.tour.start();
        }}
        onNewProject={props.onNewProject}
        onOpenProject={props.onOpenProject}
        recentProjects={props.recentProjects}
        onSelectRecentProject={props.onSelectRecentProject}
      />
      
      {/* Tour Overlay (guided onboarding) */}
      <TourOverlay
        isActive={props.tour.isActive()}
        step={props.tour.currentStep()}
        stepIndex={props.tour.currentStepIndex()}
        totalSteps={DEFAULT_TOUR_STEPS.length}
        progress={props.tour.progress()}
        isFirst={props.tour.isFirstStep()}
        isLast={props.tour.isLastStep()}
        onNext={props.tour.next}
        onPrevious={props.tour.previous}
        onSkip={props.tour.skip}
      />
      
      {/* Project Setup Wizard */}
      <ProjectSetupWizard
        projectRoot={props.pendingProjectRoot() || ''}
        pendingPaths={props.pendingPaths}
        isOpen={props.showProjectWizard()}
        onClose={() => {
          props.onCancelSetup?.();
          props.setShowProjectWizard(false);
          props.setPendingProjectRoot(null);
        }}
        onComplete={props.onProjectSetupComplete}
        onOpenProject={props.onOpenProject}
      />
    </>
  );
};
