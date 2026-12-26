import type { TimelineProject } from "@/types/timelineProject";
import type { FFXProject } from "@/types/project";
import type { DbFileRecord, DbHashRecord, DbVerificationRecord, DbOpenTabRecord } from "@/types";
import { invoke } from "@/infrastructure/tauri/invoke";

export function createFoldersFromTemplate<T>({
  caseName,
  rootPath,
  templateJson,
}: {
  caseName: string | null | undefined;
  rootPath: string;
  templateJson: string;
}) {
  return invoke<T>("create_folders_from_template", { caseName, rootPath, templateJson });
}

export function dbGetFileByPath<T>({ path, sessionId }: { path: string; sessionId: string }) {
  return invoke<T>("db_get_file_by_path", { path, sessionId });
}

export function dbGetFilesForSession<T>({ sessionId }: { sessionId: string }) {
  return invoke<T>("db_get_files_for_session", { sessionId });
}

export function dbGetHashesForFile<T>({ fileId }: { fileId: string }) {
  return invoke<T>("db_get_hashes_for_file", { fileId });
}

export function dbGetLastSession<T>() {
  return invoke<T>("db_get_last_session");
}

export function dbGetLatestHash<T>({
  algorithm,
  fileId,
  segmentIndex,
}: {
  algorithm: string;
  fileId: string;
  segmentIndex: number | null | undefined;
}) {
  return invoke<T>("db_get_latest_hash", { algorithm, fileId, segmentIndex });
}

export function dbGetOpenTabs<T>({ sessionId }: { sessionId: string }) {
  return invoke<T>("db_get_open_tabs", { sessionId });
}

export function dbGetOrCreateSession<T>({ rootPath }: { rootPath: string }) {
  return invoke<T>("db_get_or_create_session", { rootPath });
}

export function dbGetRecentSessions<T>({ limit }: { limit: number }) {
  return invoke<T>("db_get_recent_sessions", { limit });
}

export function dbGetSetting<T>({ key }: { key: string }) {
  return invoke<T>("db_get_setting", { key });
}

export function dbGetVerificationsForFile<T>({ fileId }: { fileId: string }) {
  return invoke<T>("db_get_verifications_for_file", { fileId });
}

export function dbInsertHash<T>({ hash }: { hash: DbHashRecord }) {
  return invoke<T>("db_insert_hash", { hash });
}

export function dbInsertVerification<T>({ verification }: { verification: DbVerificationRecord }) {
  return invoke<T>("db_insert_verification", { verification });
}

export function dbSaveOpenTabs<T>({ sessionId, tabs }: { sessionId: string; tabs: DbOpenTabRecord[] }) {
  return invoke<T>("db_save_open_tabs", { sessionId, tabs });
}

export function dbSetSetting<T>({ key, value }: { key: string; value: string }) {
  return invoke<T>("db_set_setting", { key, value });
}

export function dbUpsertFile<T>({ file }: { file: DbFileRecord }) {
  return invoke<T>("db_upsert_file", { file });
}

export function discoverEvidenceFiles({ dirPath, recursive }: { dirPath: string; recursive: boolean }) {
  return invoke<string[]>("discover_evidence_files", { dirPath, recursive });
}

export function getAppVersion() {
  return invoke<string>("get_app_version");
}

export function getStoredHashesOnly<T>({ inputPath }: { inputPath: string }) {
  return invoke<T>("get_stored_hashes_only", { inputPath });
}

export function projectCheckExists<T>({ rootPath }: { rootPath: string }) {
  return invoke<T>("project_check_exists", { rootPath });
}

export function projectCheckHealth<T>({ project_path }: { project_path: string }) {
  return invoke<T>("project_check_health", { project_path });
}

export function projectCheckRecovery<T>({ project_path }: { project_path: string }) {
  return invoke<T>("project_check_recovery", { project_path });
}

export function projectClearAutosave({ project_path }: { project_path: string }) {
  return invoke<void>("project_clear_autosave", { project_path });
}

export function projectCompare<T>({
  project_a,
  project_b,
}: {
  project_a: TimelineProject;
  project_b: TimelineProject;
}) {
  return invoke<T>("project_compare", { project_a, project_b });
}

export function projectCreateBackup({
  backup_type,
  project_path,
  user,
}: {
  backup_type: string;
  project_path: string;
  user: string | null | undefined;
}) {
  return invoke<string>("project_create_backup", { backup_type, project_path, user });
}

export function projectCreateVersion({ project_path }: { project_path: string }) {
  return invoke<string>("project_create_version", { project_path });
}

export function projectDbClose<T>() {
  return invoke<T>("project_db_close");
}

export function projectDbGetStats<T>() {
  return invoke<T>("project_db_get_stats");
}

export function projectDbGetUiState<T>({ key }: { key: string }) {
  return invoke<T>("project_db_get_ui_state", { key });
}

export function projectDbOpen(args: {
  cffxPath: string;
  expectedProjectId: string;
  // Preserve the raw custom_data value for native validation of legacy files.
  expectedGeneration: unknown;
  expectedSavedAt?: string;
}) {
  const { cffxPath, expectedProjectId, expectedGeneration, expectedSavedAt } = args;
  return "expectedSavedAt" in args
    ? invoke<string>("project_db_open", { cffxPath, expectedProjectId, expectedSavedAt, expectedGeneration })
    : invoke<string>("project_db_open", { cffxPath, expectedProjectId, expectedGeneration });
}

export function projectDbWalCheckpoint<T>() {
  return invoke<T>("project_db_wal_checkpoint");
}

export function projectGetDefaultPath({ rootPath }: { rootPath: string }) {
  return invoke<string>("project_get_default_path", { rootPath });
}

export function projectListVersions<T>({ project_path }: { project_path: string }) {
  return invoke<T>("project_list_versions", { project_path });
}

export function projectLoad<T>({ path }: { path: string }) {
  return invoke<T>("project_load", { path });
}

export function projectMerge<T>({
  project_a,
  project_b,
  strategy,
}: {
  project_a: TimelineProject;
  project_b: TimelineProject;
  strategy: string;
}) {
  return invoke<T>("project_merge", { project_a, project_b, strategy });
}

export function projectRecoverAutosave<T>({ project_path }: { project_path: string }) {
  return invoke<T>("project_recover_autosave", { project_path });
}

export function projectSyncBookmarks<T>({
  overwrite,
  source,
  target,
}: {
  overwrite: boolean;
  source: TimelineProject;
  target: TimelineProject;
}) {
  return invoke<T>("project_sync_bookmarks", { overwrite, source, target });
}

export function projectSyncNotes<T>({
  overwrite,
  source,
  target,
}: {
  overwrite: boolean;
  source: TimelineProject;
  target: TimelineProject;
}) {
  return invoke<T>("project_sync_notes", { overwrite, source, target });
}

export function scanForProcessedDatabases<T>({ dirPath }: { dirPath: string }) {
  return invoke<T>("scan_for_processed_databases", { dirPath });
}

export function setProjectMenuState<T>({ hasProject }: { hasProject: boolean }) {
  return invoke<T>("set_project_menu_state", { hasProject });
}

export function templateApply({ projectPath, templateId }: { projectPath: string; templateId: string }) {
  return invoke<void>("template_apply", { projectPath, templateId });
}

export function templateCreateFromProject({
  category,
  description,
  name,
  projectPath,
}: {
  category: string;
  description: string;
  name: string;
  projectPath: string;
}) {
  return invoke<string>("template_create_from_project", { category, description, name, projectPath });
}

export function templateDelete({ templateId }: { templateId: string }) {
  return invoke<void>("template_delete", { templateId });
}

export function templateExport({ outputPath, templateId }: { outputPath: string; templateId: string }) {
  return invoke<void>("template_export", { outputPath, templateId });
}

export function templateGet<T>({ templateId }: { templateId: string }) {
  return invoke<T>("template_get", { templateId });
}

export function templateImport({ filePath }: { filePath: string }) {
  return invoke<string>("template_import", { filePath });
}

export function templateList<T>() {
  return invoke<T>("template_list");
}

// Omitting sourcePath distinguishes an ordinary save from Save As.
export function saveProject<T>(project: FFXProject, path: string, sourcePath: string | null) {
  return invoke<T>("project_save", { project, path, ...(sourcePath ? { sourcePath } : {}) });
}
