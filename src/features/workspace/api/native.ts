import type { WorkspaceProfile } from "../hooks/useWorkspaceProfiles";
import { invoke } from "@/infrastructure/tauri/invoke";

export function profileAdd({ profile }: { profile: WorkspaceProfile }) {
  return invoke<void>("profile_add", { profile });
}

export function profileClone({ new_name, source_id }: { new_name: string; source_id: string }) {
  return invoke<string>("profile_clone", { new_name, source_id });
}

export function profileDelete({ id }: { id: string }) {
  return invoke<void>("profile_delete", { id });
}

export function profileExport({ id }: { id: string }) {
  return invoke<string>("profile_export", { id });
}

export function profileGet<T>({ id }: { id: string }) {
  return invoke<T>("profile_get", { id });
}

export function profileGetActive<T>() {
  return invoke<T>("profile_get_active");
}

export function profileImport({ json }: { json: string }) {
  return invoke<string>("profile_import", { json });
}

export function profileList<T>() {
  return invoke<T>("profile_list");
}

export function profileSetActive({ id }: { id: string }) {
  return invoke<void>("profile_set_active", { id });
}

export function profileUpdate({ profile }: { profile: WorkspaceProfile }) {
  return invoke<void>("profile_update", { profile });
}

export function vfsCloseContainer<T>({ containerPath }: { containerPath: string }) {
  return invoke<T>("vfs_close_container", { containerPath });
}
