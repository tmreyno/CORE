import { createMemo, For, Show } from "solid-js";
import { useWizard } from "../WizardContext";
import { currentReportHash, hasFullEvidenceSelection, groupEvidenceFiles, reportGroupStatus } from "../utils/evidenceUtils";
import type { ReportWizardProps } from "../types";
import type { Finding } from "../../types";

export function readiness(
  props: ReportWizardProps,
  selected: Set<string>,
  sources: Set<string>,
  findings: Finding[],
) {
  const warnings: string[] = [];
  const offline = new Set(props.unavailable);
  const groups = new Map(groupEvidenceFiles(props.files ?? []).map(group => [group.primaryFile.path, group]));
  const selectedPaths = new Set(selected);
  for (const [path, group] of groups) {
    if (selected.has(path)) for (const segment of group.segments) selectedPaths.add(segment.path);
  }
  if (props.pathCheck) warnings.push(props.pathCheck);
  for (const path of selected) {
    const info = props.fileInfoMap.get(path);
    const group = groups.get(path);
    const status = group ? reportGroupStatus(group, props.fileStatusMap, offline) : props.fileStatusMap?.get(path);
    const hash = currentReportHash(props.fileHashMap.get(path), info, status);
    const missing = info?.ad1?.missing_segments;
    if (!sources.has(path) || offline.has(path))
      warnings.push("Source unavailable — " + path);
    else if (missing?.length)
      warnings.push("Missing segments " + missing.join(", ") + " — " + path);
    else if (hash?.verified === false) warnings.push("Hash mismatch — " + path);
    else if (status?.status === "error")
      warnings.push((status.error || "Evidence error") + " — " + path);
    else if (hash?.verified !== true || hash.comparisonSource === "history")
      warnings.push(
        (hash
          ? "Hash calculated without a verified match"
          : "No current verification") +
          " — " +
          path,
      );
  }
  for (const [i, f] of findings.entries()) {
    if (!f.title.trim() || !f.description.trim())
      warnings.push("Finding " + (i + 1) + " needs a title and description.");
    for (const path of f.artifact_paths ?? []) {
      const source = path.split("::")[0];
      if ((path.includes("::") || sources.has(source)) && !selectedPaths.has(source))
        warnings.push(
          (f.title || "Finding " + (i + 1)) +
            " references evidence outside the report — " +
            source,
        );
    }
  }
  return warnings;
}

export function ReportReadiness() {
  const ctx = useWizard();
  const has = (step: string) => ctx.activeSteps().some((s) => s.id === step);
  const issues = createMemo(() => {
    const selected = ctx.selectedEvidence();
    const warnings = readiness(
      ctx.props,
      selected,
      new Set(ctx.groupedEvidence().map((g) => g.primaryFile.path)),
      has("findings") ? ctx.findings() : [],
    );
    if (has("evidence") && !selected.size)
      warnings.unshift("No evidence selected.");
    return warnings;
  });
  return (
    <Show when={has("evidence") || has("findings")}>
      <section
        class="border border-border rounded-md p-3 text-xs space-y-2"
        aria-label="Report readiness"
      >
        <h4 class="font-medium">
          Report readiness · {issues().length}{" "}
          {issues().length === 1 ? "warning" : "warnings"}
        </h4>
        <Show when={has("evidence") && !hasFullEvidenceSelection(ctx.groupedEvidence(), ctx.selectedEvidence())}>
          <p>Project-wide appendices are omitted because this report excludes evidence sources.</p>
        </Show>
        <Show when={issues().length}>
          <ul class="text-warning max-h-32 overflow-auto space-y-1 break-all select-text">
            <For each={issues()}>{(message) => <li>{message}</li>}</For>
          </ul>
          <p>
            Review these items before issuing the report. Findings tied to excluded evidence are omitted.
          </p>
          <div class="flex gap-3">
            <Show when={has("evidence")}>
              <button
                class="text-accent"
                onClick={() => ctx.goToStep("evidence")}
              >
                Review evidence
              </button>
            </Show>
            <Show when={has("findings")}>
              <button
                class="text-accent"
                onClick={() => ctx.goToStep("findings")}
              >
                Review findings
              </button>
            </Show>
          </div>
        </Show>
      </section>
    </Show>
  );
}
