import { createEffect, createSignal, on, onCleanup } from "solid-js";
import { invoke } from "@tauri-apps/api/core";
import { isTauri } from "../utils/platform";
import type { DiscoveredFile } from "../types";

// Check the exact registered paths, including individually added images
// outside the scan folder. A path check is not an integrity verification.
export function useEvidenceAvailability(
  project: () => string | undefined,
  files: () => DiscoveredFile[],
  scanning: () => boolean,
) {
  const [offline, setOffline] = createSignal<string[]>([]);
  const [checking, setChecking] = createSignal(false);
  const [error, setError] = createSignal("");
  let generation = 0;
  async function check() {
    const id = ++generation;
    const paths = [...new Set(files().map((file) => file.path))];
    setError("");
    if (!project() || !isTauri || scanning() || !paths.length) {
      setOffline([]);
      setChecking(false);
      return;
    }
    setChecking(true);
    const missing: string[] = [];
    try {
      for (let n = 0; n < paths.length; n += 8) {
        const batch = paths.slice(n, n + 8);
        const found = await Promise.all(
          batch.map((path) => invoke<boolean>("path_exists", { path })),
        );
        if (id !== generation) return;
        batch.forEach((path, i) => {
          if (!found[i]) missing.push(path);
        });
      }
      setOffline(missing);
    } catch {
      if (id === generation)
        setError(
          "Could not check evidence paths. Check drive access and try again.",
        );
    } finally {
      if (id === generation) setChecking(false);
    }
  }
  createEffect(
    on([project, files, scanning], () => {
      generation++;
      setOffline([]);
      setError("");
      setChecking(false);
      if (!isTauri || !project() || scanning() || !files().length) return;
      setChecking(true);
      const timer = setTimeout(() => void check(), 150);
      onCleanup(() => {
        clearTimeout(timer);
        generation++;
      });
    }),
  );
  return { offline, checking, error, check };
}
