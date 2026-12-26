// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * MergeProjectsWizard — Modal wizard for merging multiple .cffx projects.
 *
 * Supports two modes:
 *  1. **Standard merge**: Select 2+ .cffx files → merge into a new output file
 *  2. **Merge into open project** (`currentProjectPath` prop set):
 *     - The current project is pinned and cannot be removed
 *     - Only 1 additional project is needed
 *     - Output defaults to the current project path (overwrite)
 *     - Collection data reconciliation is shown when conflicts are detected
 *
 * Steps:
 * 1. Select .cffx files to merge
 * 2. Review project summaries, reconcile collections, configure settings
 * 3. Execute merge and show results
 *
 * Sub-components live in sibling files:
 *   - SelectStep, ProjectSummaryCard, GlobalExaminersPanel
 *   - CollectionReconciliation — collection diff/reconcile UI
 *   - MergingStep, CompleteStep
 *   - helpers.ts (formatting), types.ts (interfaces)
 */

import { Component, createSignal, For, Show, createMemo } from "solid-js";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  HiOutlineDocumentDuplicate,
  HiOutlineExclamationTriangle,
  HiOutlineXMark,
  HiOutlineFolder,
} from "@/shared/components/icons";
import { analyzeProjects, executeMerge } from "../../api/projectMerge";
import type {
  MergeProjectsWizardProps,
  WizardStep,
  ProjectMergeSummary,
  MergeResult,
  MergeSourceAssignment,
  GlobalExaminer,
  ReconciliationChoices,
  MergeExclusions,
  MergeDataCategory,
  MergeEvidenceFileSummary,
  MergeCocSummary,
  MergeCollectionSummary,
  MergeFormSummary,
} from "./types";
import { SelectStep } from "./SelectStep";
import { ProjectSummaryCard } from "./ProjectSummaryCard";
import { GlobalExaminersPanel } from "./GlobalExaminersPanel";
import { MergingStep } from "./MergingStep";
import { CompleteStep } from "./CompleteStep";
import {
  CollectionReconciliation,
  detectConflicts,
} from "./CollectionReconciliation";
import { DataCategorySelector } from "./DataCategorySelector";
import { isTauri } from "@/utils/platform";

const BROWSER_PROJECT_PICKER_MESSAGE =
  "Project file selection is available in the desktop app. In browser preview, open a .cffx project directly from Open Project.";
const BROWSER_SAVE_PICKER_MESSAGE =
  "Merged project save browsing is available in the desktop app. In browser preview, enter the output path manually.";

const MergeProjectsWizard: Component<MergeProjectsWizardProps> = (props) => {
  // --- Mode ---
  const isMergeIntoOpen = () => !!props.currentProjectPath;

  // --- State ---
  const [step, setStep] = createSignal<WizardStep>("select");
  const [cffxPaths, setCffxPaths] = createSignal<string[]>(
    props.currentProjectPath ? [props.currentProjectPath] : [],
  );
  const [summaries, setSummaries] = createSignal<ProjectMergeSummary[]>([]);
  const [ownerOverrides, setOwnerOverrides] = createSignal<Record<string, string>>({});
  const [mergedName, setMergedName] = createSignal(
    isMergeIntoOpen() ? "" : "Merged Project",
  );
  const [outputPath, setOutputPath] = createSignal(
    props.currentProjectPath || "",
  );
  const [mergeResult, setMergeResult] = createSignal<MergeResult | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [analyzing, setAnalyzing] = createSignal(false);
  const [expandedSections, setExpandedSections] = createSignal<Set<string>>(new Set());
  const [customOwnerMode, setCustomOwnerMode] = createSignal<Set<string>>(new Set());

  // Collection reconciliation state
  const [reconciliationChoices, setReconciliationChoices] =
    createSignal<ReconciliationChoices>({});
  const [excludedCollectionIds, setExcludedCollectionIds] =
    createSignal<Set<string>>(new Set());

  // --- Granular merge selection state ---
  /** Category-level skipping (unchecked categories are skipped entirely) */
  const [skippedCategories, setSkippedCategories] =
    createSignal<Set<string>>(new Set());
  /** Per-item exclusion sets — items toggled off by user */
  const [excludedEvidenceFileIds, setExcludedEvidenceFileIds] =
    createSignal<Set<string>>(new Set());
  const [excludedCocItemIds, setExcludedCocItemIds] =
    createSignal<Set<string>>(new Set());
  const [excludedFormIds, setExcludedFormIds] =
    createSignal<Set<string>>(new Set());

  // --- Toggle helpers for per-item selection ---
  const toggleId = (setter: typeof setExcludedEvidenceFileIds, id: string) => {
    setter((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const toggleAllItems = <T extends { id: string }>(
    setter: typeof setExcludedEvidenceFileIds,
    items: T[],
    include: boolean,
  ) => {
    setter((prev) => {
      const next = new Set(prev);
      for (const item of items) {
        if (include) next.delete(item.id);
        else next.add(item.id);
      }
      return next;
    });
  };

  const toggleCategory = (categoryId: MergeDataCategory) => {
    setSkippedCategories((prev) => {
      const next = new Set(prev);
      if (next.has(categoryId)) next.delete(categoryId);
      else next.add(categoryId);
      return next;
    });
  };

  // --- Section expand/collapse ---
  const toggleSection = (key: string) => {
    setExpandedSections((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };
  const isSectionExpanded = (key: string) => expandedSections().has(key);

  // --- Custom owner toggle ---
  const toggleCustomOwner = (cffxPath: string) => {
    setCustomOwnerMode((prev) => {
      const next = new Set(prev);
      if (next.has(cffxPath)) next.delete(cffxPath);
      else next.add(cffxPath);
      return next;
    });
  };
  const isCustomOwner = (cffxPath: string) => customOwnerMode().has(cffxPath);

  // --- Derived state ---
  // In merge-into-open mode, only 1 additional project is needed (2 total with the pinned one)
  const canProceedToReview = createMemo(() =>
    isMergeIntoOpen()
      ? cffxPaths().length >= 2 // current + at least 1 incoming
      : cffxPaths().length >= 2,
  );

  const globalExaminers = createMemo<GlobalExaminer[]>(() => {
    const seen = new Map<string, GlobalExaminer>();
    for (const s of summaries()) {
      for (const ex of s.examiners) {
        const key = (ex.displayName || ex.name).toLowerCase();
        const existing = seen.get(key);
        if (existing) {
          if (!existing.projects.includes(s.name)) existing.projects.push(s.name);
        } else {
          seen.set(key, { ...ex, projects: [s.name] });
        }
      }
    }
    return [...seen.values()];
  });

  const totalStats = createMemo(() => {
    const s = summaries();
    return {
      evidence: s.reduce((a, p) => a + p.evidenceFileCount, 0),
      hashes: s.reduce((a, p) => a + p.hashCount, 0),
      sessions: s.reduce((a, p) => a + p.sessionCount, 0),
      activity: s.reduce((a, p) => a + p.activityCount, 0),
      bookmarks: s.reduce((a, p) => a + p.bookmarkCount, 0),
      notes: s.reduce((a, p) => a + p.noteCount, 0),
      reports: s.reduce((a, p) => a + p.reportCount, 0),
    };
  });

  // --- Step 1: Add project files ---
  const handleAddProjects = async () => {
    if (!isTauri) {
      setError(BROWSER_PROJECT_PICKER_MESSAGE);
      return;
    }

    const selected = await open({
      multiple: !isMergeIntoOpen(), // Only allow single select in merge-into-open mode
      filters: [{ name: "CORE-FFX Projects", extensions: ["cffx"] }],
      title: isMergeIntoOpen()
        ? "Select a .cffx project to merge into the current project"
        : "Select .cffx project files to merge",
    });
    if (selected) {
      const paths = Array.isArray(selected) ? selected : [selected];
      const newPaths = [...cffxPaths()];
      for (const p of paths) {
        if (!newPaths.includes(p)) newPaths.push(p);
      }
      setCffxPaths(newPaths);
    }
  };

  const handleRemoveProject = (path: string) => {
    // Never remove the pinned current project
    if (isMergeIntoOpen() && path === props.currentProjectPath) return;
    setCffxPaths((prev) => prev.filter((p) => p !== path));
    setSummaries((prev) => prev.filter((s) => s.cffxPath !== path));
  };

  // --- Step 1 → 2: Analyze ---
  const handleAnalyze = async () => {
    setAnalyzing(true);
    setError(null);
    try {
      const results = await analyzeProjects(cffxPaths());
      setSummaries(results);

      // Initialize owner overrides
      const initialOwners: Record<string, string> = {};
      for (const s of results) {
        if (s.ownerName) {
          initialOwners[s.cffxPath] = s.ownerName;
        } else if (s.examiners.length > 0) {
          const owner =
            s.examiners.find((e) => e.role === "project owner") ||
            s.examiners.find((e) => e.role === "session user") ||
            s.examiners[0];
          initialOwners[s.cffxPath] = owner.displayName || owner.name;
        } else {
          initialOwners[s.cffxPath] = "";
        }
      }
      setOwnerOverrides(initialOwners);

      // Set default merged name
      if (isMergeIntoOpen()) {
        // Keep current project name in merge-into-open mode
        const currentSummary = results.find(
          (s) => s.cffxPath === props.currentProjectPath,
        );
        if (currentSummary && !mergedName()) {
          setMergedName(currentSummary.name);
        }
      } else {
        if (results.length > 0 && mergedName() === "Merged Project") {
          setMergedName(results[0].name);
        }
      }

      // Set default output path
      if (!isMergeIntoOpen() && results.length > 0 && !outputPath()) {
        const firstPath = results[0].cffxPath;
        const dir = firstPath.substring(0, firstPath.lastIndexOf("/"));
        setOutputPath(`${dir}/${results[0].name}_merged.cffx`);
      }
      // In merge-into-open mode, outputPath was already set to currentProjectPath

      // Initialize reconciliation: default all conflicts to "keep-current"
      if (isMergeIntoOpen() && props.currentProjectPath) {
        const conflicts = detectConflicts(results, props.currentProjectPath);
        const defaultChoices: ReconciliationChoices = {};
        for (const c of conflicts) {
          defaultChoices[c.key] = "keep-current";
        }
        setReconciliationChoices(defaultChoices);
        setExcludedCollectionIds(new Set<string>());
      }

      setStep("review");
    } catch (e) {
      setError(`Failed to analyze projects: ${e}`);
    } finally {
      setAnalyzing(false);
    }
  };

  // --- Step 2: Choose output path ---
  const handleChooseOutput = async () => {
    if (!isTauri) {
      setError(BROWSER_SAVE_PICKER_MESSAGE);
      return;
    }

    const selected = await save({
      filters: [{ name: "CORE-FFX Project", extensions: ["cffx"] }],
      title: "Save merged project as",
      defaultPath: outputPath() || undefined,
    });
    if (selected) {
      setOutputPath(selected);
      const name = selected.split("/").pop()?.replace(".cffx", "") || mergedName();
      setMergedName(name);
    }
  };

  // --- Step 2 → 3: Execute merge ---
  const handleMerge = async () => {
    if (!outputPath()) {
      setError("Please choose an output path");
      return;
    }
    setStep("merging");
    setError(null);
    try {
      const overrides = ownerOverrides();
      const ownerAssignments: MergeSourceAssignment[] = cffxPaths().map((path) => ({
        cffxPath: path,
        ownerName: overrides[path] || "",
      }));

      // Build MergeExclusions from all selection state
      const exclusions: MergeExclusions = {
        skipCategories: [...skippedCategories()],
        excludeEvidenceFileIds: [...excludedEvidenceFileIds()],
        excludeCocItemIds: [...excludedCocItemIds()],
        excludeCollectionIds: [...excludedCollectionIds()],
        excludeFormSubmissionIds: [...excludedFormIds()],
      };

      // Add reconciliation choices for merge-into-open mode
      if (isMergeIntoOpen() && props.currentProjectPath) {
        const conflicts = detectConflicts(summaries(), props.currentProjectPath);
        const choices = reconciliationChoices();
        for (const c of conflicts) {
          if ((choices[c.key] || "keep-current") === "keep-current") {
            exclusions.excludeCollectionIds!.push(c.incoming.collection.id);
          } else {
            exclusions.excludeCollectionIds!.push(c.current.collection.id);
          }
        }
      }

      // Clean up empty arrays to avoid sending unnecessary data
      const hasExclusions =
        (exclusions.skipCategories?.length ?? 0) > 0 ||
        (exclusions.excludeEvidenceFileIds?.length ?? 0) > 0 ||
        (exclusions.excludeCocItemIds?.length ?? 0) > 0 ||
        (exclusions.excludeCollectionIds?.length ?? 0) > 0 ||
        (exclusions.excludeFormSubmissionIds?.length ?? 0) > 0;

      const result = await executeMerge(
        cffxPaths(),
        outputPath(),
        mergedName(),
        undefined,
        ownerAssignments,
        hasExclusions ? exclusions : undefined,
      );
      setMergeResult(result);
      if (result.success) {
        setStep("complete");
      } else {
        setError(result.error || "Unknown merge error");
        setStep("review");
      }
    } catch (e) {
      setError(`Merge failed: ${e}`);
      setStep("review");
    }
  };

  // --- Step 4: Load merged project ---
  const handleLoadMerged = () => {
    if (isMergeIntoOpen() && props.currentProjectPath) {
      // Reload the current project to pick up merged data
      props.onMergeComplete?.(props.currentProjectPath);
    } else {
      const result = mergeResult();
      if (result?.cffxPath) props.onMergeComplete?.(result.cffxPath);
    }
    props.onClose();
  };

  return (
    <div class="modal-overlay" onClick={(e) => e.target === e.currentTarget && props.onClose()}>
      <div class="modal-content w-[680px] max-h-[85vh] flex flex-col" role="dialog" aria-modal="true" aria-labelledby="merge-wizard-title">
        {/* Header */}
        <div class="modal-header">
          <div class="flex items-center gap-2">
            <HiOutlineDocumentDuplicate class="w-4 h-4 text-accent" />
            <h2 id="merge-wizard-title" class="text-sm font-semibold text-txt">
              {isMergeIntoOpen() ? "Merge Into Project" : "Merge Projects"}
            </h2>
          </div>
          <button class="icon-btn-sm" onClick={props.onClose} aria-label="Close">
            <HiOutlineXMark class="w-4 h-4" />
          </button>
        </div>

        {/* Step indicator */}
        <div class="px-4 pt-3 pb-2 flex items-center gap-2 text-xs text-txt-muted border-b border-border">
          <span classList={{ "text-accent font-semibold": step() === "select" }}>1. Select</span>
          <span>→</span>
          <span classList={{ "text-accent font-semibold": step() === "review" }}>2. Review</span>
          <span>→</span>
          <span classList={{ "text-accent font-semibold": step() === "merging" || step() === "complete" }}>3. Merge</span>
        </div>

        {/* Body */}
        <div class="modal-body overflow-y-auto flex-1">
          {/* Error */}
          <Show when={error()}>
            <div class="flex items-center gap-2 p-3 rounded-lg bg-error/10 text-error text-sm mb-4">
              <HiOutlineExclamationTriangle class="w-4 h-4 shrink-0" />
              <span>{error()}</span>
            </div>
          </Show>

          {/* Step 1 */}
          <Show when={step() === "select"}>
            <SelectStep
              cffxPaths={cffxPaths()}
              currentProjectPath={props.currentProjectPath}
              onAddProjects={handleAddProjects}
              onRemoveProject={handleRemoveProject}
            />
          </Show>

          {/* Step 2 */}
          <Show when={step() === "review"}>
            <div class="col gap-3">
              {/* Data category selector */}
              <DataCategorySelector
                skippedCategories={skippedCategories()}
                onToggleCategory={toggleCategory}
                summaries={summaries()}
              />

              {/* Project summaries */}
              <div>
                <h3 class="text-sm font-semibold text-txt mb-2">Projects to Merge</h3>
                <p class="text-xs text-txt-muted mb-2">
                  Expand sections and uncheck individual items to exclude them from the merge.
                </p>
                <div class="col gap-3">
                  <For each={summaries()}>
                    {(summary) => (
                      <ProjectSummaryCard
                        summary={summary}
                        ownerOverride={ownerOverrides()[summary.cffxPath] || ""}
                        globalExaminers={globalExaminers()}
                        isCustomOwner={isCustomOwner(summary.cffxPath)}
                        onToggleCustomOwner={() => toggleCustomOwner(summary.cffxPath)}
                        onOwnerChange={(val) =>
                          setOwnerOverrides((prev) => ({ ...prev, [summary.cffxPath]: val }))
                        }
                        isSectionExpanded={isSectionExpanded}
                        onToggleSection={toggleSection}
                        /* Per-item selection */
                        excludedEvidenceFileIds={excludedEvidenceFileIds()}
                        onToggleEvidence={(id) => toggleId(setExcludedEvidenceFileIds, id)}
                        onToggleAllEvidence={(items: MergeEvidenceFileSummary[], include: boolean) =>
                          toggleAllItems(setExcludedEvidenceFileIds, items, include)
                        }
                        excludedCocItemIds={excludedCocItemIds()}
                        onToggleCoc={(id) => toggleId(setExcludedCocItemIds, id)}
                        onToggleAllCoc={(items: MergeCocSummary[], include: boolean) =>
                          toggleAllItems(setExcludedCocItemIds, items, include)
                        }
                        excludedCollectionIds={excludedCollectionIds()}
                        onToggleCollection={(id) => toggleId(setExcludedCollectionIds, id)}
                        onToggleAllCollections={(items: MergeCollectionSummary[], include: boolean) =>
                          toggleAllItems(setExcludedCollectionIds, items, include)
                        }
                        excludedFormIds={excludedFormIds()}
                        onToggleForm={(id) => toggleId(setExcludedFormIds, id)}
                        onToggleAllForms={(items: MergeFormSummary[], include: boolean) =>
                          toggleAllItems(setExcludedFormIds, items, include)
                        }
                      />
                    )}
                  </For>
                </div>
              </div>

              {/* Global examiners */}
              <Show when={globalExaminers().length > 0}>
                <GlobalExaminersPanel
                  examiners={globalExaminers()}
                  isExpanded={isSectionExpanded("__global_examiners")}
                  onToggle={() => toggleSection("__global_examiners")}
                />
              </Show>

              {/* Collection reconciliation (merge-into-open mode only) */}
              <Show when={isMergeIntoOpen() && props.currentProjectPath}>
                <CollectionReconciliation
                  summaries={summaries()}
                  currentProjectPath={props.currentProjectPath!}
                  choices={reconciliationChoices()}
                  onChoiceChange={(key, choice) =>
                    setReconciliationChoices((prev) => ({ ...prev, [key]: choice }))
                  }
                  excludedIds={excludedCollectionIds()}
                  onToggleExcluded={(id) =>
                    setExcludedCollectionIds((prev) => {
                      const next = new Set(prev);
                      if (next.has(id)) next.delete(id);
                      else next.add(id);
                      return next;
                    })
                  }
                />
              </Show>

              {/* Merge totals */}
              <div class="p-3 rounded-lg bg-bg-panel border border-border">
                <h3 class="text-sm font-semibold text-txt mb-2">Merge Summary (before dedup)</h3>
                <div class="grid grid-cols-4 gap-2 text-xs text-txt-secondary">
                  <span classList={{ "line-through opacity-50": skippedCategories().has("evidence") }}>
                    Evidence: {totalStats().evidence - excludedEvidenceFileIds().size}
                    {excludedEvidenceFileIds().size > 0 && ` (−${excludedEvidenceFileIds().size})`}
                  </span>
                  <span classList={{ "line-through opacity-50": skippedCategories().has("evidence") }}>
                    Hashes: {totalStats().hashes}
                  </span>
                  <span classList={{ "line-through opacity-50": skippedCategories().has("activity") }}>
                    Sessions: {totalStats().sessions}
                  </span>
                  <span classList={{ "line-through opacity-50": skippedCategories().has("activity") }}>
                    Activity: {totalStats().activity}
                  </span>
                  <span classList={{ "line-through opacity-50": skippedCategories().has("bookmarks_notes") }}>
                    Bookmarks: {totalStats().bookmarks}
                  </span>
                  <span classList={{ "line-through opacity-50": skippedCategories().has("bookmarks_notes") }}>
                    Notes: {totalStats().notes}
                  </span>
                  <span classList={{ "line-through opacity-50": skippedCategories().has("reports") }}>
                    Reports: {totalStats().reports}
                  </span>
                  <span>Projects: {summaries().length}</span>
                </div>
                <Show when={skippedCategories().size > 0}>
                  <div class="mt-1.5 text-2xs text-warning">
                    {skippedCategories().size} {skippedCategories().size === 1 ? "category" : "categories"} excluded from merge
                  </div>
                </Show>
              </div>

              {/* Merged project settings */}
              <div>
                <h3 class="text-sm font-semibold text-txt mb-2">
                  {isMergeIntoOpen() ? "Project Settings" : "Merged Project"}
                </h3>
                <div class="col gap-3">
                  <div class="form-group">
                    <label class="label">Project Name</label>
                    <input
                      class="input-sm"
                      value={mergedName()}
                      onInput={(e) => setMergedName(e.currentTarget.value)}
                      placeholder="Merged project name"
                    />
                  </div>
                  <Show when={!isMergeIntoOpen()}>
                    <div class="form-group">
                      <label class="label">Output Path</label>
                      <div class="flex items-center gap-2">
                        <input
                          class="input-sm flex-1"
                          value={outputPath()}
                          onInput={(e) => setOutputPath(e.currentTarget.value)}
                          placeholder="Path for the merged .cffx file"
                        />
                        <button class="btn btn-secondary" onClick={handleChooseOutput}>
                          <HiOutlineFolder class="w-4 h-4" />
                        </button>
                      </div>
                    </div>
                  </Show>
                </div>
              </div>
            </div>
          </Show>

          {/* Step 3 */}
          <Show when={step() === "merging"}>
            <MergingStep projectCount={summaries().length} />
          </Show>

          {/* Step 4 */}
          <Show when={step() === "complete"}>
            <CompleteStep mergeResult={mergeResult()} />
          </Show>
        </div>

        {/* Footer */}
        <div class="modal-footer justify-end">
          <Show when={step() === "select"}>
            <button class="btn btn-secondary" onClick={props.onClose}>Cancel</button>
            <button
              class="btn btn-primary"
              disabled={!canProceedToReview() || analyzing()}
              onClick={handleAnalyze}
            >
              {analyzing() ? "Analyzing…" : "Review & Merge"}
            </button>
          </Show>
          <Show when={step() === "review"}>
            <button class="btn btn-secondary" onClick={() => setStep("select")}>Back</button>
            <button
              class="btn btn-primary"
              disabled={!outputPath() || !mergedName()}
              onClick={handleMerge}
            >
              {isMergeIntoOpen() ? "Merge Into Project" : "Merge Projects"}
            </button>
          </Show>
          <Show when={step() === "complete"}>
            <button class="btn btn-secondary" onClick={props.onClose}>Close</button>
            <Show when={mergeResult()?.cffxPath || isMergeIntoOpen()}>
              <button class="btn btn-primary" onClick={handleLoadMerged}>
                {isMergeIntoOpen() ? "Reload Project" : "Open Merged Project"}
              </button>
            </Show>
          </Show>
        </div>
      </div>
    </div>
  );
};

export default MergeProjectsWizard;
