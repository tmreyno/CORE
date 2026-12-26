import type { TimelineProject } from "@/types/timelineProject";
import { invoke } from "@/infrastructure/tauri/invoke";

export function pluginOpenerOpenPath<T>({ path }: { path: string }) {
  return invoke<T>("plugin:opener|open_path", { path });
}

export function timelineComputeVisualization<T>({ project }: { project: TimelineProject }) {
  return invoke<T>("timeline_compute_visualization", { project });
}

export function timelineExport<T>({ exported_by, project }: { exported_by: string; project: TimelineProject }) {
  return invoke<T>("timeline_export", { exported_by, project });
}

export function timelineExportJson({ exported_by, project }: { exported_by: string; project: TimelineProject }) {
  return invoke<string>("timeline_export_json", { exported_by, project });
}
