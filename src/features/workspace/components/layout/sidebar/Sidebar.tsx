// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * Sidebar — Vertical icon bar for the left panel.
 *
 * Sub-components:
 *   - SidebarButton (icon button with optional badge)
 *   - SectionDivider (thin hr with optional label)
 *   - contextMenuItems (12 menu builders)
 */

import { type Component, Show } from "solid-js";
import { ThemeSwitcher } from "@/features/settings/components/ThemeSwitcher";
import { ContextMenu, createContextMenu } from "@/shared/components/ContextMenu";
import {
  HiOutlineArchiveBox,
  HiOutlineChartBar,
  HiOutlineClipboardDocumentList,
  HiOutlineClock,
  HiOutlineArrowUpTray,
  HiOutlineMagnifyingGlass,
  HiOutlineCog6Tooth,
  HiOutlineSquares2x2,
  HiOutlineQueueList,
  HiOutlineDocumentDuplicate,
  HiOutlineQuestionMarkCircle,
  HiOutlineCommandLine,
  HiOutlineBookmark,
  HiOutlineRectangleGroup,
  HiOutlineCircleStack,
} from "@/shared/components/icons";
import { isFullEdition } from "@/utils/edition";
import type { SidebarProps } from "./types";
import { SidebarButton } from "./SidebarButton";
import { SectionDivider } from "./SectionDivider";
import {
  viewModeMenuItems,
  dashboardMenuItems,
  evidenceMenuItems,
  processedMenuItems,
  caseDocsMenuItems,
  activityMenuItems,
  bookmarkMenuItems,
  reportMenuItems,
  exportMenuItems,
  searchMenuItems,
  settingsMenuItems,
  helpMenuItems,
} from "./contextMenuItems";

export const Sidebar: Component<SidebarProps> = (props) => {
  const toggleViewMode = () => {
    props.onViewModeChange(props.viewMode() === "tabs" ? "unified" : "tabs");
  };

  /** Returns true when the module is enabled (or when no mode filter is active). */
  const mod = (m: import("@/features/settings/components/preferences").FeatureModule) =>
    !props.isModuleEnabled || props.isModuleEnabled(m);

  const visibleTab = () =>
    !props.collapsed?.() && !props.reportsActive && props.activeTab();
  const contextMenu = createContextMenu();

  return (
    <nav
      aria-label="Main navigation"
      class="workspace-nav flex flex-col items-center gap-0.5 py-2 px-1 overflow-y-auto overflow-x-hidden shrink-0 bg-bg-secondary border-r border-border h-full w-[72px]"
    >
      {/* Investigation destinations */}
      <Show when={isFullEdition()}>
        <SidebarButton
          label="Project"
          active={visibleTab() === "dashboard"}
          onClick={() => props.onTabChange("dashboard")}
          onContextMenu={(e) => contextMenu.open(e, dashboardMenuItems(props))}
          title="Project Dashboard"
        >
          <HiOutlineRectangleGroup class="w-4 h-4" />
        </SidebarButton>
      </Show>

      <Show when={isFullEdition() || mod("forensicExplorer")}>
        <SidebarButton
          label="Evidence"
          active={visibleTab() === "evidence"}
          onClick={() => props.onTabChange("evidence")}
          onContextMenu={(e) => contextMenu.open(e, evidenceMenuItems(props))}
          title="Evidence Containers"
        >
          <HiOutlineArchiveBox class="w-4 h-4" />
        </SidebarButton>
      </Show>

      <Show when={isFullEdition()}>
        <SidebarButton
          label="Search"
          onClick={props.onSearch}
          onContextMenu={(e) => {
            if (props.hasProject?.())
              contextMenu.open(e, searchMenuItems(props));
          }}
          disabled={!props.hasProject?.()}
          title={
            props.hasProject?.() ? "Search" : "Search (open a project first)"
          }
          shortcut="⌘F"
        >
          <HiOutlineMagnifyingGlass class="w-4 h-4" />
        </SidebarButton>
      </Show>

      <Show when={isFullEdition()}>
        <SidebarButton
          label="Findings"
          active={visibleTab() === "bookmarks"}
          onClick={() => props.onTabChange("bookmarks")}
          onContextMenu={(e) => contextMenu.open(e, bookmarkMenuItems(props))}
          title="Findings · Bookmarks and notes"
          badge={
            (props.bookmarkCount?.() || 0) + (props.noteCount?.() || 0) ||
            undefined
          }
          badgeColor="accent"
        >
          <HiOutlineBookmark class="w-4 h-4" />
        </SidebarButton>
      </Show>

      <Show when={isFullEdition()}>
        <SidebarButton
          label="Reports"
          active={props.reportsActive}
          onClick={props.onHistory ?? props.onReport}
          onContextMenu={(e) => {
            if (props.hasProject?.())
              contextMenu.open(e, reportMenuItems(props));
          }}
          disabled={!props.hasProject?.()}
          title={
            props.hasProject?.()
              ? "Report history and new reports"
              : "Reports (open a project first)"
          }
        >
          <HiOutlineClipboardDocumentList class="w-4 h-4" />
        </SidebarButton>
      </Show>
      <Show when={isFullEdition()}>
        <SidebarButton
          label="Activity"
          active={visibleTab() === "activity"}
          onClick={() => props.onTabChange("activity")}
          onContextMenu={(e) => contextMenu.open(e, activityMenuItems(props))}
          title="Activity Timeline"
        >
          <HiOutlineClock class="w-4 h-4" />
        </SidebarButton>
      </Show>

      <SectionDivider />
      <Show when={props.collectionMode}>
        <SidebarButton
          label="Collect"
          title="New collection"
          disabled={!props.hasProject?.()}
          onClick={props.onEvidenceCollection}
        >
          <HiOutlineArchiveBox class="w-4 h-4" />
        </SidebarButton>
        <SidebarButton
          label="Collections"
          title="Existing collections"
          disabled={!props.hasProject?.()}
          onClick={props.onEvidenceCollectionList}
        >
          <HiOutlineQueueList class="w-4 h-4" />
        </SidebarButton>
        <SidebarButton
          label="Custody"
          title="Chain of custody"
          disabled={!props.hasProject?.()}
          onClick={() => props.onReportType?.("chain_of_custody")}
        >
          <HiOutlineClipboardDocumentList class="w-4 h-4" />
        </SidebarButton>
      </Show>
      <Show when={isFullEdition() && mod("searchAnalysis")}>
        <SidebarButton
          label="Databases"
          active={visibleTab() === "processed"}
          onClick={() => props.onTabChange("processed")}
          onContextMenu={(e) => contextMenu.open(e, processedMenuItems(props))}
          title="Processed Databases"
        >
          <HiOutlineChartBar class="w-4 h-4" />
        </SidebarButton>
      </Show>

      <Show when={isFullEdition() && mod("documentReview")}>
        <SidebarButton
          label="Case documents"
          active={visibleTab() === "casedocs"}
          onClick={() => props.onTabChange("casedocs")}
          onContextMenu={(e) => contextMenu.open(e, caseDocsMenuItems(props))}
          title="Case Documents"
        >
          <HiOutlineClipboardDocumentList class="w-4 h-4" />
        </SidebarButton>
      </Show>

      <Show when={mod("reportExport")}>
        <SidebarButton
          label="Drives"
          active={visibleTab() === "drives"}
          onClick={() => props.onTabChange("drives")}
          title="Drives & Volumes"
        >
          <HiOutlineCircleStack class="w-4 h-4" />
        </SidebarButton>
      </Show>

      {/* Spacer */}
      <div class="flex-1" />

      {/* Tools */}
      <SectionDivider />

      <Show
        when={isFullEdition() && props.onDeduplication && mod("searchAnalysis")}
      >
        <SidebarButton
          label="Dedup"
          onClick={props.onDeduplication}
          title="File Deduplication"
          disabled={!props.hasDiscoveredFiles()}
        >
          <HiOutlineDocumentDuplicate class="w-4 h-4" />
        </SidebarButton>
      </Show>

      <Show when={props.onCommandPalette}>
        <SidebarButton
          label="Commands"
          onClick={props.onCommandPalette}
          title="Command Palette"
          shortcut="⌘K"
        >
          <HiOutlineCommandLine class="w-4 h-4" />
        </SidebarButton>
      </Show>

      <SectionDivider />

      {/* Project Actions */}
      <Show when={mod("reportExport")}>
        <SidebarButton
          label="Export files"
          onClick={props.onExport}
          onContextMenu={(e) => {
            if (props.hasProject?.())
              contextMenu.open(e, exportMenuItems(props));
          }}
          disabled={!props.hasProject?.()}
          title={
            props.hasProject?.()
              ? "Export Files"
              : "Export Files (open a project first)"
          }
        >
          <HiOutlineArrowUpTray class="w-4 h-4" />
        </SidebarButton>
      </Show>

      <SectionDivider />

      {/* View Mode Toggle */}
      <SidebarButton
        label="View"
        onClick={toggleViewMode}
        onContextMenu={(e) => contextMenu.open(e, viewModeMenuItems(props))}
        title={
          props.viewMode() === "tabs"
            ? "Switch to Unified View"
            : "Switch to Tab View"
        }
      >
        <Show
          when={props.viewMode() === "tabs"}
          fallback={<HiOutlineSquares2x2 class="w-4 h-4" />}
        >
          <HiOutlineQueueList class="w-4 h-4" />
        </Show>
      </SidebarButton>

      <SectionDivider />

      {/* Utility */}
      <ThemeSwitcher
        compact
        theme={props.theme}
        resolvedTheme={props.resolvedTheme}
        cycleTheme={props.cycleTheme}
      />

      <SidebarButton
        label="Settings"
        onClick={props.onSettings}
        onContextMenu={(e) => contextMenu.open(e, settingsMenuItems(props))}
        title="Settings"
        shortcut="⌘,"
      >
        <HiOutlineCog6Tooth class="w-4 h-4" />
      </SidebarButton>

      <Show when={props.onHelp}>
        <SidebarButton
          label="Help"
          onClick={props.onHelp}
          onContextMenu={(e) => contextMenu.open(e, helpMenuItems(props))}
          title="User guide"
        >
          <HiOutlineQuestionMarkCircle class="w-4 h-4" />
        </SidebarButton>
      </Show>

      {/* Context Menu (portal-rendered) */}
      <ContextMenu
        items={contextMenu.items()}
        position={contextMenu.position()}
        onClose={contextMenu.close}
      />
    </nav>
  );
};
