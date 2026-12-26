import { invoke } from "@/infrastructure/tauri/invoke";

export function listDrives<T>() {
  return invoke<T>("list_drives");
}
