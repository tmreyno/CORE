import type { ReportProjectScope } from "@/features/projects/api/useProjectDbSync";
import { invoke } from "@/infrastructure/tauri/invoke";

export function batchHash<T>({ algorithm, files }: { algorithm: string; files: unknown[] }) {
  return invoke<T>("batch_hash", { algorithm, files });
}

export function batchHashPaths<T>({ algorithm, paths }: { algorithm: string; paths: string[] }) {
  return invoke<T>("batch_hash", { algorithm, paths });
}

export function checkFullDiskAccess<T>() {
  return invoke<T>("check_full_disk_access");
}

export function checkpointWithMode<T>({ mode }: { mode: string | null | undefined }) {
  return invoke<T>("project_db_wal_checkpoint", { mode });
}

export function containerGetChildrenAtAddrV2<T>({
  addr,
  containerPath,
  parentPath,
}: {
  addr: number;
  containerPath: string;
  parentPath: string;
}) {
  return invoke<T>("container_get_children_at_addr_v2", { addr, containerPath, parentPath });
}

export function containerGetRootChildrenV2<T>({ containerPath }: { containerPath: string }) {
  return invoke<T>("container_get_root_children_v2", { containerPath });
}

export function getCurrentUsername() {
  return invoke<string>("get_current_username");
}

export function getHostname() {
  return invoke<string>("get_hostname");
}

export function getSystemStats<T>() {
  return invoke<T>("get_system_stats");
}

export function listDirectory<T>({ path }: { path: string }) {
  return invoke<T>("list_directory", { path });
}

export function logicalInfo<T>({ includeTree, inputPath }: { includeTree: boolean; inputPath: string }) {
  return invoke<T>("logical_info", { includeTree, inputPath });
}

export function logicalInfoFast<T>({ inputPath }: { inputPath: string }) {
  return invoke<T>("logical_info_fast", { inputPath });
}

export function markStartupReady<T>() {
  return invoke<T>("mark_startup_ready");
}

export function mmapHexGetFileSize({ path }: { path: string }) {
  return invoke<number>("mmap_hex_get_file_size", { path });
}

export function openFullDiskAccessSettings() {
  return invoke<void>("open_full_disk_access_settings");
}

export function pathExists({ path }: { path: string }) {
  return invoke<boolean>("path_exists", { path });
}

export function pathIsDirectory({ path }: { path: string }) {
  return invoke<boolean>("path_is_directory", { path });
}

export function pluginDialogExists({ path }: { path: string }) {
  return invoke<boolean>("plugin:dialog|exists", { path });
}

export function portableEnsureDirs() {
  return invoke<string>("portable_ensure_dirs");
}

export function portableGetStatus<T>() {
  return invoke<T>("portable_get_status");
}

export function projectDbGetAllCollectedItems<T>() {
  return invoke<T>("project_db_get_all_collected_items");
}

export function projectDbGetCocItems<T>(args: {
  caseNumber: string | null | undefined;
  reportScope?: ReportProjectScope;
}) {
  const { caseNumber, reportScope } = args;
  return "reportScope" in args
    ? invoke<T>("project_db_get_coc_items", { caseNumber, reportScope })
    : invoke<T>("project_db_get_coc_items", { caseNumber });
}

export function projectDbGetCollectedItems<T>({ collectionId }: { collectionId: string }) {
  return invoke<T>("project_db_get_collected_items", { collectionId });
}

export function projectDbGetEvidenceCollections<T>({
  caseNumber,
}: {
  caseNumber: string | null | undefined;
}) {
  return invoke<T>("project_db_get_evidence_collections", { caseNumber });
}

export function readFileChunk<T>({
  offset,
  path,
  size,
}: {
  offset: number;
  path: string;
  size: number;
}) {
  return invoke<T>("read_file_chunk", { offset, path, size });
}

export function scanDirectory<T>({ dirPath }: { dirPath: string }) {
  return invoke<T>("scan_directory", { dirPath });
}

export function scanDirectoryRecursive<T>({ dirPath }: { dirPath: string }) {
  return invoke<T>("scan_directory_recursive", { dirPath });
}

export function scanDirectoryStreaming({ dirPath, recursive }: { dirPath: string; recursive: boolean }) {
  return invoke<number>("scan_directory_streaming", { dirPath, recursive });
}

export function scanProcessedDatabases<T>({ path, recursive }: { path: string; recursive: boolean }) {
  return invoke<T>("scan_processed_databases", { path, recursive });
}

export function writeTextFile<T>({ content, path }: { content: string; path: string }) {
  return invoke<T>("write_text_file", { content, path });
}
