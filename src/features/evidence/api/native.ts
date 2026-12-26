import { invoke } from "@/infrastructure/tauri/invoke";

export function archiveExtractEntry({
  containerPath,
  entryPath,
}: {
  containerPath: string;
  entryPath: string;
}) {
  return invoke<string>("archive_extract_entry", { containerPath, entryPath });
}

export function archiveGetMetadata<T>({ containerPath }: { containerPath: string }) {
  return invoke<T>("archive_get_metadata", { containerPath });
}

export function archiveGetTree<T>({ containerPath }: { containerPath: string }) {
  return invoke<T>("archive_get_tree", { containerPath });
}

export function cancelExport({ operationId }: { operationId: string }) {
  return invoke<boolean>("cancel_export", { operationId });
}

export function containerGetInfoV2<T>({
  containerPath,
  includeTree,
}: {
  containerPath: string;
  includeTree: boolean;
}) {
  return invoke<T>("container_get_info_v2", { containerPath, includeTree });
}

export function containerGetItemMetadataV2<T>({
  containerPath,
  itemAddr,
}: {
  containerPath: string;
  itemAddr: number;
}) {
  return invoke<T>("container_get_item_metadata_v2", { containerPath, itemAddr });
}

export function containerGetItemsMetadataV2<T>({
  containerPath,
  itemAddrs,
}: {
  containerPath: string;
  itemAddrs: number[];
}) {
  return invoke<T>("container_get_items_metadata_v2", { containerPath, itemAddrs });
}

export function containerGetStatusV2<T>({ containerPath }: { containerPath: string }) {
  return invoke<T>("container_get_status_v2", { containerPath });
}

export function lazyGetChildren<T>({
  containerPath,
  limit,
  offset,
  parentPath,
}: {
  containerPath: string;
  limit: number | null | undefined;
  offset: number | null | undefined;
  parentPath: string;
}) {
  return invoke<T>("lazy_get_children", { containerPath, limit, offset, parentPath });
}

export function lazyGetContainerSummary<T>({ containerPath }: { containerPath: string }) {
  return invoke<T>("lazy_get_container_summary", { containerPath });
}

export function lazyGetRootChildren<T>({
  containerPath,
  limit,
  offset,
}: {
  containerPath: string;
  limit: number | null | undefined;
  offset: number | null | undefined;
}) {
  return invoke<T>("lazy_get_root_children", { containerPath, limit, offset });
}

export function lazyGetSettings<T>() {
  return invoke<T>("lazy_get_settings");
}

export function lazyUpdateSettings<T>({
  batchSize,
  largeContainerThreshold,
  paginationThreshold,
}: {
  batchSize: number | null | undefined;
  largeContainerThreshold: number | null | undefined;
  paginationThreshold: number | null | undefined;
}) {
  return invoke<T>("lazy_update_settings", { batchSize, largeContainerThreshold, paginationThreshold });
}

export function nestedContainerClearCache<T>() {
  return invoke<T>("nested_container_clear_cache");
}

export function nestedContainerGetInfo<T>({
  nestedEntryPath,
  parentContainerPath,
}: {
  nestedEntryPath: string;
  parentContainerPath: string;
}) {
  return invoke<T>("nested_container_get_info", { nestedEntryPath, parentContainerPath });
}

export function nestedContainerGetTree<T>({
  nestedEntryPath,
  parentContainerPath,
}: {
  nestedEntryPath: string;
  parentContainerPath: string;
}) {
  return invoke<T>("nested_container_get_tree", { nestedEntryPath, parentContainerPath });
}

export function vfsExportStatus({ directory }: { directory: string | undefined }) {
  return invoke<string>("vfs_export_status", { directory });
}

export function vfsExportVerified<T>({
  containerPath,
  destination,
  operationId,
  progress,
  project,
  root,
  stream,
}: {
  containerPath: string;
  destination: string;
  operationId: string;
  progress: unknown;
  project: import("@/features/projects/state/ntfsExport").NtfsExportScope | null;
  root: string;
  stream: string | null | undefined;
}) {
  return invoke<T>("vfs_export_verified", {
    containerPath,
    destination,
    operationId,
    progress,
    project,
    root,
    stream,
  });
}

export function vfsListDir<T>({ containerPath, dirPath }: { containerPath: string; dirPath: string }) {
  return invoke<T>("vfs_list_dir", { containerPath, dirPath });
}

export function vfsMountImage<T>({ containerPath }: { containerPath: string }) {
  return invoke<T>("vfs_mount_image", { containerPath });
}

export function updatePartialSettings<T>(
  settings: Partial<{
    batchSize: number;
    largeContainerThreshold: number;
    paginationThreshold: number;
  }>,
) {
  return invoke<T>("lazy_update_settings", settings);
}
