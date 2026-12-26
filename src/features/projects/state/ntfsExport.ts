import type { ActivityLogEntry, ProjectStateSignals, ProjectStateSetters } from "./types";

type Project = {
  signals: Pick<ProjectStateSignals, "project" | "projectPath" | "currentSessionId">;
  update: ProjectStateSetters["setProject"];
  markModified: () => void;
};
export type NtfsExportScope = { projectId: string; projectPath: string; sessionId: string; user: string };
type Binding = { owner: Project; scope: NtfsExportScope };
export type ExportReceipt = { activity?: ActivityLogEntry; auditError?: string };

// The single export dialog is a sibling of the application router. Resolve
// only a unique active project in this WebView. Disposed owners cannot receive
// results, and exports without a project remain available.
const owners = new Set<Project>();
export function registerNtfsProject(owner: Project) {
  owners.add(owner);
  return () => { owners.delete(owner); };
}

function active(): Binding | null | undefined {
  let binding: Binding | undefined;
  for (const owner of owners) {
    const project = owner.signals.project();
    if (!project) continue;
    const projectPath = owner.signals.projectPath();
    const sessionId = owner.signals.currentSessionId();
    const session = project.sessions.find(s => s.session_id === sessionId && !s.ended_at);
    if (binding || !project.project_id || !projectPath || !sessionId || !session?.user) return null;
    binding = { owner, scope: { projectId: project.project_id, projectPath, sessionId, user: session.user } };
  }
  return binding;
}

export function captureNtfsProject() {
  const original = active();
  const current = () => {
    const now = active();
    return original !== null && now !== null && now?.owner === original?.owner &&
      now?.scope.projectId === original?.scope.projectId && now?.scope.projectPath === original?.scope.projectPath &&
      now?.scope.sessionId === original?.scope.sessionId && now?.scope.user === original?.scope.user;
  };
  function receive(
    receipt: ExportReceipt, operationId: string, path: string,
    state: "completed" | "cancelled" | "failed", digest?: string,
  ): string {
    if (!original) return "";
    if (receipt.auditError) return "Project history could not be saved. " + receipt.auditError;
    const a = receipt.activity;
    const info = a?.details;
    if (!a || a.id !== operationId || a.action !== "ntfs_export" || a.category !== "export" ||
        a.user !== original.scope.user || a.file_path !== path || info?.operationId !== operationId ||
        info.sessionId !== original.scope.sessionId || info.projectId !== original.scope.projectId ||
        info.status !== state || info.manifestSha256 !== digest) {
      return "Project history could not be confirmed. Check the original project database.";
    }
    // Native code has already committed both rows. Never send the event
    // through logActivity again, or attach it to a different session.
    if (!current()) return "Export recorded in the original project database.";
    try {
      const project = original.owner.signals.project()!;
      if (!project.activity_log.some(item => item.id === a.id)) {
        const activity_log = [a, ...project.activity_log].slice(0, project.activity_log_limit || 1000);
        original.owner.update({ ...project, activity_log });
        original.owner.markModified();
      }
      return "";
    } catch {
      return "Export recorded in the project database. The workspace history could not be refreshed.";
    }
  }
  return { scope: original?.scope, current, receive };
}
