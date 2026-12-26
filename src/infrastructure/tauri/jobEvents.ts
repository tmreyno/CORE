import { listen, type EventCallback } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

// A global listener also receives events sent to other windows. Scope
// progress to the owning case, including when two cases share an image.
export function listenForJob<T>(name: string, callback: EventCallback<T>) {
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
    return listen<T>(name, callback);
  }
  return listen<T>(name, callback, { target: getCurrentWindow().label });
}
