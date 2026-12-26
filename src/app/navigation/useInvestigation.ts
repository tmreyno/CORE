// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { createEffect, createMemo, on, batch } from "solid-js";
import { sourceKey } from "@/features/projects/state/reviewWorkspace";
import { open } from "@tauri-apps/plugin-dialog";
import { createContextMenuBuilders, useEntryNavigation } from "@/hooks";
import { useAppHandlers } from "@/app/hooks/useAppHandlers";
import type { DiscoveredFile } from "@/types";
import {
  timelineEntry, fileKey, layoutDefaults, eventGroup, type Layout, type Verdict,
} from "@/features/workspace/components/investigation/Workspace";
import { evidenceEvents, savedFocus, type ExaminationFocus } from "@/features/examination/components/navigation";
import type { ExaminationFinding } from "@/features/examination/components/types";
import { timelineInstant } from "@/features/timeline/timelineOrder";
import { entryTarget, resolveEntry, resolveIntegrityTarget } from "@/features/bookmarks/components/bookmarks/entryTarget";
import type { SelectedEntry } from "@/features/evidence/components/EvidenceTree";
import { isTauri } from "@/utils/platform";
import type { AppServices } from "@/app/useAppServices";
import type { ProjectWorkflow } from "@/app/lifecycle/useProjectWorkflow";
import type { ViewerActions } from "@/app/navigation/useViewerActions";
import type { ReviewTabs } from "@/app/navigation/useReviewTabs";
import type { Workspace } from "@/app/layout/useWorkspace";

export function useInvestigation({ services, workspace, tabs, viewer, projects }: {
  services: AppServices;
  projects: ProjectWorkflow;
  viewer: ViewerActions;
  tabs: ReviewTabs;
  workspace: Workspace;
}) {
  const { toast, projectManager, fileManager, processedDbManager, hashManager } = services;
  const { refreshDocuments, handleScanEvidence, getSaveOptions, reviewChanged } = projects;
  const { setBookmarkEntry } = viewer;
  const { centerPaneTabs, activateTab } = tabs;
  const {
    showPanel, records, setRecords, setReportsVisible, setOverview, setBookmarkNotesTab, setPendingOnly,
    setFindingsFilter, presets, setLayout, setPresets, setActivityView,
    inspection, setInspection, requestEvidenceEvents,
  } = workspace;
  const {
    setCollapsed: setLeftCollapsed, setWidth: setLeftWidth, width: leftWidth, collapsed: leftCollapsed,
  } = workspace.panels.left;
  const {
    setShowSearchPanel, setShowReportWizard, setShowSettingsPanel, setShowCommandPalette,
    setShowDedupPanel,
  } = workspace.modals;
  const { setSelectedContainerEntry, setEntryContentViewMode, selectedContainerEntry } = workspace.views;
  const { setLeftPanelMode, leftPanelMode } = workspace.leftPanel;
  const {
    setWidth: setRightWidth, setCollapsed: setRightCollapsed, width: rightWidth,
    collapsed: rightCollapsed,
  } = workspace.panels.right;

  // ===========================================================================
  // App Handlers — location selection & quick actions (extracted to useAppHandlers)
  // ===========================================================================

  const handleBookmarkActive = () => {
    if (!projectManager.hasProject()) {
      toast.info("Open a project to save bookmarks");
      return;
    }
    const entry = activeHashEntry();
    if (!entry || entry.isDir) {
      toast.info("Open a file inside an evidence container to bookmark it");
      return;
    }
    setBookmarkEntry(entry);
  };

  const { handleLocationSelect, handleQuickAction, commands: actions } = useAppHandlers({
    onBookmarkActive: handleBookmarkActive,
    processedDbManager,
    fileManager,
    hashManager,
    projectManager,
    centerPaneTabs,
    toast,
    setLeftPanelTab: showPanel,
    setLeftCollapsed,
    handleScanEvidence,
    setShowSearchPanel,
    setShowReportWizard,
    setShowSettingsPanel,
    setShowCommandPalette,
    setShowDedupPanel,
  });

  // ===========================================================================
  // Entry Navigation (extracted to useEntryNavigation hook)
  // ===========================================================================

  const entryNav = useEntryNavigation({
    fileManager,
    centerPaneTabs,
    processedDbManager,
    setSelectedContainerEntry,
    setEntryContentViewMode,
    toast,
    logActivity: projectManager.logActivity,
  });

  // Context menu builders from useAppActions
  const { getFileContextMenuItems } = createContextMenuBuilders({
    fileManager,
    hashManager,
    projectManager,
    toast,
    buildSaveOptions: getSaveOptions,
    onOpenEvidenceFile: centerPaneTabs.openEvidenceFile,
  });

  const activeHashEntry = (): SelectedEntry | null => {
    const tab = centerPaneTabs.activeTab();
    if (tab?.type === "entry" && tab.entry) return tab.entry;
    if (tab?.type === "document" && tab.documentEntry) return tab.documentEntry;
    if (tab) return null;
    return selectedContainerEntry();
  };

  const parentFileForEntry = (entry: SelectedEntry): DiscoveredFile | null => {
    const active = fileManager.activeFile();
    if (active?.path === entry.containerPath || (entry.isDiskFile && active?.path === entry.entryPath)) {
      return active;
    }

    return (
      fileManager
        .discoveredFiles()
        .find((file) => file.path === entry.containerPath || (entry.isDiskFile && file.path === entry.entryPath)) ??
      null
    );
  };

  const sourcesByPath=createMemo(()=>new Map(fileManager.discoveredFiles().map(file=>[file.path,file])));
  const reviewList=createMemo(()=>{
    const sources=sourcesByPath();
    return [...records().values()].filter(r=>{
      const source=sources.get(r.entry.containerPath);
      return source && r.source===sourceKey(source);
    }).sort((a,b)=>b.at.localeCompare(a.at));
  });
  const reviewEntry=createMemo(()=>{
    const entry=centerPaneTabs.activeTab()?.entry;
    if(projectManager.hasProject() && entry && !entry.isDir && !entry.isDiskFile && sourcesByPath().has(entry.containerPath))return entry;
  });
  function assess(entry:SelectedEntry,decision?:Verdict){
    const parent=sourcesByPath().get(entry.containerPath);
    if(!parent)return;
    const key=fileKey(entry), source=sourceKey(parent);
    const previous=records().get(key);
    const status=decision??(previous?.source===source?previous.status:"Pending");
    if(!decision && previous?.source===source && reviewList()[0]===previous)return;
    const {metadata:_metadata,ntfs:_ntfs,...target}=entry;
    setRecords(prev=>new Map(prev).set(key,{entry:target,source,status,at:new Date().toISOString()}));
    if(decision)projectManager.logActivity("file","assess",decision+" · "+entry.name,entryTarget(entry).target_path,{itemAddr:entry.itemAddr});
    reviewChanged();
  }
  createEffect(on(reviewEntry,entry=>{if(entry)assess(entry);}));
  function focusFor(entry: SelectedEntry) {
    const current = inspection();
    return current?.key === fileKey(entry) ? current.focus : undefined;
  }
  function saveExamination(entry: SelectedEntry, item: ExaminationFinding, timeline = false) {
    if (!projectManager.hasProject()) return;
    const target = entryTarget(entry);
    const existing = projectManager.project()?.bookmarks?.find(bookmark => {
      const saved = bookmark.context?.entry as SelectedEntry | undefined;
      return bookmark.target_path === target.target_path && saved && fileKey(saved) === fileKey(entry)
        && savedFocus(bookmark.context).initialId === item.id;
    });
    const dated = timeline && !!item.timestamp && !!timelineInstant(item.timestamp);
    const context = {
      ...target.context,
      searchQuery: focusFor(entry)?.query,
      matchType: focusFor(entry)?.query ? "content" : undefined,
      coverage: focusFor(entry)?.coverage,
      ...existing?.context,
      examination: item,
      timeline: dated || existing?.context?.timeline === true,
    };
    if (existing) {
      if (dated && !existing.context?.timeline) projectManager.updateBookmark(existing.id, { context });
    } else {
      projectManager.addBookmark({
        target_type: "file", name: item.title, target_path: target.target_path, context,
        tags: [item.kind === "message" ? "Email" : item.kind === "page" ? "PDF page" : "Forensic artifact"],
        notes: item.description,
      });
    }
    if (dated) {
      requestEvidenceEvents(n => n + 1);
      showPanel("activity");
      setActivityView("Timeline");
      toast.success("Evidence event saved", item.title);
    } else {
      toast.success(existing ? "Already bookmarked" : "Bookmark saved", item.title);
    }
  }
  const timelineEvents = createMemo(() => [
    ...evidenceEvents(projectManager.project()?.bookmarks),
    ...(projectManager.project()?.activity_log ?? []),
  ]);
  function openReviewFile(entry: SelectedEntry, focus?: ExaminationFocus) {
    setInspection(focus ? {key: fileKey(entry), focus} : undefined);
    const existing=centerPaneTabs.tabs().find(t=>t.entry && fileKey(t.entry)===fileKey(entry));
    if(existing)return activateTab(existing.id);
    setReportsVisible(false);setOverview(false);
    const parent=sourcesByPath().get(entry.containerPath);
    if(parent)fileManager.setActiveFile(parent);
    entryNav.handleSelectEntry(entry);
  }
  function openIntegrityFinding(source: string, path: string) {
    workspace.integrity.navigate(true, source, path);
    showPanel("dashboard");
  }
  function openFinding(item:import("@/types/project").ProjectBookmark|import("@/types/project").ProjectNote){
    const issue = resolveIntegrityTarget(item, fileManager.discoveredFiles());
    if (issue) return openIntegrityFinding(issue.source, issue.path);
    const entry=resolveEntry(item,fileManager.discoveredFiles());
    showPanel("bookmarks");setBookmarkNotesTab("all");setPendingOnly(false);
    setFindingsFilter("name" in item?item.name:item.title);
    if(entry)openReviewFile(entry, savedFocus("context" in item ? item.context : undefined));
    else if(item.target_path){
      const source=sourcesByPath().get(item.target_path);
      if(source)void entryNav.handleSelectEvidenceFile(source);
    }
  }
  function eventTarget(e:import("@/types/project").ActivityLogEntry):(()=>void)|undefined{
    if (e.action === "evidence_event") {
      const saved = projectManager.project()?.bookmarks.find(b => b.id === e.details?.bookmarkId);
      return saved ? () => openFinding(saved) : undefined;
    }
    const group=eventGroup(e);
    if(group==="Reports & exports" && /report/i.test(e.action+" "+e.description))return ()=>{setOverview(false);setReportsVisible(true);};
    if(group==="Findings")return ()=>{showPanel("bookmarks");setBookmarkNotesTab("all");setPendingOnly(false);setFindingsFilter(e.file_path??"");};
    if(!e.file_path)return;
    const file=e.details?.containerPath == null && sourcesByPath().get(e.file_path);
    if(file)return ()=>{showPanel("evidence");void entryNav.handleSelectEvidenceFile(file);};
    const entry=timelineEntry(e,reviewList());
    if(entry)return ()=>openReviewFile(entry);
  }
  function applyLayout(name:Layout,reset=false){
    const fallback=layoutDefaults(name);
    const value=(!reset&&presets()[name])||fallback;
    const width=(n:number,defaultWidth:number)=>Number.isFinite(n)?Math.min(Math.max(250,n),Math.max(260,Math.floor(window.innerWidth*.4))):defaultWidth;
    batch(()=>{
      setLayout(name);
      showPanel(name==="Findings"?"bookmarks":name==="Report"?"dashboard":"evidence");
      if(name==="Findings")setBookmarkNotesTab("all");
      if(name==="Report"){setOverview(false);setReportsVisible(true);}
      setLeftPanelMode(value.mode==="unified"?"unified":"tabs");
      setLeftWidth(width(value.left,fallback.left));setRightWidth(width(value.right,fallback.right));
      setLeftCollapsed(value.hideLeft===true);setRightCollapsed(value.hideRight===true);
      if(reset)setPresets(prev=>({...prev,[name]:undefined}));
    });
  }
  function saveLayout(name:Layout){
    setPresets({...presets(),[name]:{left:leftWidth(),right:rightWidth(),hideLeft:leftCollapsed(),hideRight:rightCollapsed(),mode:leftPanelMode()}});
    toast.success("Layout saved",name+" · this project");
  }

  const handleHashActive = () => {
    const entry = activeHashEntry();
    if (entry && !entry.isDir) {
      void hashManager.hashEntry(entry, parentFileForEntry(entry));
      return;
    }

    const active = fileManager.activeFile();
    if (active) void hashManager.hashSingleFile(active);
  };

  const changeLocation = async (role: "evidence_path" | "processed_db_path" | "case_documents_path" | "exports_path") => {
    if (!isTauri) return toast.info("Open the desktop app to change project folders");
    const projectId = projectManager.project()?.project_id;
    const path = await open({ directory: true, multiple: false, title: "Choose project folder" });
    if (!path || projectId !== projectManager.project()?.project_id) return;
    const locations = projectManager.projectLocations();
    if (!locations) return toast.info("Project locations unavailable");
    projectManager.updateLocations({ ...locations, [role]:path, auto_discovered:false, configured_at:new Date().toISOString() });
    if (role === "case_documents_path") refreshDocuments(path);
    if (role === "processed_db_path") await handleLocationSelect(path, "processed");
    if (role === "evidence_path") fileManager.setScanDir(path);
    toast.success("Project folder updated", path);
  };

  return {
    openReviewFile, openIntegrityFinding, actions, entryNav, handleHashActive, activeHashEntry, handleLocationSelect,
    handleQuickAction, changeLocation, eventTarget, getFileContextMenuItems, reviewList, openFinding,
    applyLayout, saveLayout, parentFileForEntry, reviewEntry, assess,
    focusFor, saveExamination, timelineEvents,
  };
}

export type Investigation = ReturnType<typeof useInvestigation>;
