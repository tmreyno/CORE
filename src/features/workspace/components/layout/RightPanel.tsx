// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { Show, type Component, type Accessor, type Setter } from "solid-js";
import { MetadataPanel } from "@/features/viewers/components/metadata/MetadataPanel";
import { TreePanel } from "@/features/evidence/components/TreePanel";
import { SimpleActivityPanel } from "@/features/activity/components/SimpleActivityPanel";
import { ViewerMetadataPanel } from "@/features/viewers/components/ViewerMetadataPanel";
import { LinkedDataPanel } from "@/features/collections/components/LinkedDataPanel";
import { EvidenceCollectionSummaryPanel } from "@/features/collections/components/EvidenceCollectionSummaryPanel";
import { SystemIdentitySummaryPanel } from "@/features/analysis/components/SystemIdentitySummaryPanel";
import type { LinkedDataNode } from "@/features/collections/components/LinkedDataTree";
import type { TabViewMode } from "../tab-bar/types";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree/types";
import type { ContainerInfo, DiscoveredFile, ParsedMetadata } from "@/types";
import type { ViewerMetadata } from "@/types/viewerMetadata";
import type { Activity } from "@/types/activity";
import type { CenterTabType } from "./CenterPane";

export interface RightPanelProps {
  // Panel state
  collapsed: Accessor<boolean>;
  width: Accessor<number>;
  
  // View mode
  currentViewMode: Accessor<TabViewMode>;
  setRequestViewMode: Setter<"info" | "hex" | "text" | "pdf" | "export" | null>;
  
  // Hex/Metadata view
  hexMetadata: Accessor<ParsedMetadata | null>;
  hexNavigator: Accessor<((offset: number, size?: number) => void) | null>;
  
  // File info
  activeFile: Accessor<DiscoveredFile | null>;
  activeFileInfo: Accessor<ContainerInfo | undefined>;
  selectedEntry: Accessor<SelectedEntry | null>;
  
  // Viewer metadata (from ContainerEntryViewer)
  viewerMetadata?: Accessor<ViewerMetadata | null>;
  activeTabType?: Accessor<CenterTabType | null>;

  // Linked data (from EvidenceCollectionPanel)
  linkedDataNodes?: Accessor<LinkedDataNode[]>;
  onLinkedNodeClick?: (node: LinkedDataNode) => void;

  // Project state (for evidence collection summary)
  hasProject?: Accessor<boolean>;
  
  // Activities (simplified)
  activities: Accessor<Activity[]>;
  onCancelActivity?: (id: string) => void;
  onClearActivity?: (id: string) => void;
  onPauseActivity?: (id: string) => void;
  onResumeActivity?: (id: string) => void;
}

/**
 * RightPanel - Right sidebar with metadata, tree view, or activity progress.
 * Switches view based on current view mode and active tab type.
 * 
 * Priority: Export > Hex Metadata > Viewer Metadata (entry/document tabs) > Tree View
 */
export const RightPanel: Component<RightPanelProps> = (props) => {
  /** Whether the active tab is a container entry or case document (uses ContainerEntryViewer) */
  const isViewerTab = () => {
    const tabType = props.activeTabType?.();
    return tabType === "entry" || tabType === "document";
  };

  /** Whether the active tab is an evidence collection */
  const isCollectionTab = () => props.activeTabType?.() === "collection";

  const shouldShowEvidenceSummaries = () =>
    props.currentViewMode() !== "export" &&
    !isCollectionTab() &&
    props.hasProject?.() &&
    props.activeFile();

  return (
    <Show when={!props.collapsed()}>
      <aside class="right-panel" style={{ width: `${props.width()}px` }}>
        <h2 class="px-3 py-2 border-b border-border text-xs font-medium">
          Inspector · {props.currentViewMode() === "export" ? "Running jobs" : isCollectionTab() ? "Linked records" :
            isViewerTab() ? "File metadata" : props.currentViewMode() === "hex" ? "Hex metadata" : "Evidence details"}
        </h2>
        {/* Activity View */}
        <Show when={props.currentViewMode() === "export"}>
          <SimpleActivityPanel
            activities={props.activities()}
            onCancel={props.onCancelActivity}
            onClear={props.onClearActivity}
            onPause={props.onPauseActivity}
            onResume={props.onResumeActivity}
          />
        </Show>
        
        {/* Hex Metadata View (for evidence file hex mode) */}
        <Show when={props.currentViewMode() === "hex" && !isViewerTab()}>
          <MetadataPanel 
            metadata={props.hexMetadata()}
            containerInfo={props.activeFileInfo()}
            fileInfo={props.activeFile() ? {
              path: props.activeFile()!.path,
              filename: props.activeFile()!.filename,
              size: props.activeFile()!.size,
              created: props.activeFile()!.created,
              modified: props.activeFile()!.modified,
              container_type: props.activeFile()!.container_type,
              segment_count: props.activeFile()!.segment_count
            } : null}
            selectedEntry={props.selectedEntry()}
            onRegionClick={(offset) => {
              // Request DetailPanel to switch to hex view mode
              props.setRequestViewMode("hex");
              
              // Retry function to wait for HexViewer to mount
              const tryNavigate = (attempts: number) => {
                const nav = props.hexNavigator();
                if (nav) {
                  nav(offset);
                } else if (attempts > 0) {
                  // HexViewer not mounted yet, retry
                  setTimeout(() => tryNavigate(attempts - 1), 100);
                }
              };
              
              // Start retrying after a small delay for view mode to switch
              setTimeout(() => tryNavigate(5), 100);
            }}
          />
        </Show>

        {/* Linked Data Panel (for collection tabs) */}
        <Show when={isCollectionTab() && props.currentViewMode() !== "export"}>
          <LinkedDataPanel
            nodes={props.linkedDataNodes?.() ?? []}
            onNodeClick={props.onLinkedNodeClick}
          />
        </Show>

        {/* Viewer Metadata (for entry/document tabs with ContainerEntryViewer) */}
        <Show when={isViewerTab() && props.viewerMetadata?.() && props.currentViewMode() !== "export"}>
          <Show when={shouldShowEvidenceSummaries()}>
            <SystemIdentitySummaryPanel
              activeFile={props.activeFile}
              hasProject={props.hasProject!}
            />
          </Show>
          <ViewerMetadataPanel metadata={props.viewerMetadata!()!} />
        </Show>
        
        {/* Tree View (default - when no viewer metadata and not hex/export/collection) */}
        <Show when={
          props.currentViewMode() !== "export" && 
          !(props.currentViewMode() === "hex" && !isViewerTab()) &&
          !(isViewerTab() && props.viewerMetadata?.()) &&
          !isCollectionTab()
        }>
          {/* Evidence Collection Summary (when a container is selected and project is loaded) */}
          <Show when={shouldShowEvidenceSummaries()}>
            <SystemIdentitySummaryPanel
              activeFile={props.activeFile}
              hasProject={props.hasProject!}
            />
            <EvidenceCollectionSummaryPanel
              activeFile={props.activeFile}
              hasProject={props.hasProject!}
            />
          </Show>

          {/* Container tree info (always visible below collection summary or standalone) */}
          <TreePanel info={props.activeFileInfo()} />
        </Show>
      </aside>
    </Show>
  );
};
