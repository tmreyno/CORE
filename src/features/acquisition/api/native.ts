import { invoke } from "@/infrastructure/tauri/invoke";

export function createDirectory<T>({ path }: { path: string }) {
  return invoke<T>("create_directory", { path });
}

export function readTextFile({ path }: { path: string }) {
  return invoke<string>("read_text_file", { path });
}
