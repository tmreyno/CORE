import { invoke } from "@/infrastructure/tauri/invoke";

export function pluginOpenerOpenPath<T>({ path }: { path: string }) {
  return invoke<T>("plugin:opener|open_path", { path });
}
