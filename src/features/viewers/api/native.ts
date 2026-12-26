import { invoke } from "@/infrastructure/tauri/invoke";

export function ad1VerifyEmbedded<T>({ path }: { path: string }) {
  return invoke<T>("ad1_verify_embedded", { path });
}

export function containerExtractEntryToTemp({
  containerPath,
  dataAddr,
  entryPath,
  entrySize,
  isArchiveEntry,
  isVfsEntry,
}: {
  containerPath: string;
  dataAddr: number | null | undefined;
  entryPath: string;
  entrySize: number;
  isArchiveEntry: boolean;
  isVfsEntry: boolean;
}) {
  return invoke<string>("container_extract_entry_to_temp", {
    containerPath,
    dataAddr,
    entryPath,
    entrySize,
    isArchiveEntry,
    isVfsEntry,
  });
}

export function viewerGetBinaryInfo<T>({ path }: { path: string }) {
  return invoke<T>("viewer_get_binary_info", { path });
}

export function viewerGetBinaryInfoSource<T>({ source }: { source: unknown }) {
  return invoke<T>("viewer_get_binary_info_source", { source });
}

export function viewerReadBinaryBase64Chunk<T>({
  offset,
  path,
  size,
}: {
  offset: number;
  path: string;
  size: number;
}) {
  return invoke<T>("viewer_read_binary_base64_chunk", { offset, path, size });
}

export function viewerReadBinarySourceBase64Chunk<T>({
  offset,
  size,
  source,
}: {
  offset: number;
  size: number;
  source: unknown;
}) {
  return invoke<T>("viewer_read_binary_source_base64_chunk", { offset, size, source });
}
