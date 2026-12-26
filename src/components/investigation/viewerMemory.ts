import {
  createContext,
  createEffect,
  createSignal,
  on,
  onCleanup,
  useContext,
} from "solid-js";
import type { HashSourceInput } from "../../api/commands";

export interface ViewPosition {
  page?: number;
  zoom?: number;
  top?: number;
  left?: number;
  offset?: number;
  size?: number;
  firstByte?: number;
}

export function cleanPosition(input: unknown): ViewPosition {
  const result: ViewPosition = {};
  if (!input || typeof input !== "object") return result;
  const value = input as ViewPosition;
  for (const k of [
    "page",
    "offset",
    "size",
    "firstByte",
    "top",
    "left",
  ] as const) {
    const n = value[k];
    if (typeof n === "number" && Number.isSafeInteger(n) && n >= 0)
      result[k] = n;
  }
  if (typeof value.zoom === "number" && value.zoom >= 0.25 && value.zoom <= 3)
    result.zoom = value.zoom;
  return result;
}

export class ViewerMemory {
  private positions = new Map<string, ViewPosition>();
  constructor(private dirty: () => void) {}
  restore(saved: unknown) {
    this.positions.clear();
    if (Array.isArray(saved))
      for (const pair of saved.slice(-200)) {
        if (Array.isArray(pair) && typeof pair[0] === "string")
          this.positions.set(pair[0], cleanPosition(pair[1]));
      }
  }
  snapshot() {
    return [...this.positions];
  }
  get(key: string) {
    return this.positions.get(key);
  }
  put(key: string, position: ViewPosition) {
    const clean = cleanPosition(position);
    if (!key || JSON.stringify(clean) === JSON.stringify(this.get(key))) return;
    this.positions.delete(key);
    if (this.positions.size >= 200)
      this.positions.delete(this.positions.keys().next().value!);
    this.positions.set(key, clean);
    this.dirty();
  }
}
export const ViewerContext = createContext<ViewerMemory>();
export function documentKey(path: string, source?: HashSourceInput | null) {
  return (
    "doc:" +
    JSON.stringify(
      source?.containerPath || source?.path
        ? [
            source.containerPath,
            source.path,
            source.nestedArchivePath,
            source.entryPath,
            source.itemAddr,
            source.size,
          ]
        : [path],
    )
  );
}

export function useDocumentPosition(
  key: () => string,
  ready: () => boolean,
  scale?: () => number,
  setScale?: (value: number) => void,
) {
  const memory = useContext(ViewerContext);
  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  createEffect(
    on([key, ready, viewport], ([id, loaded, node]) => {
      if (!memory || !loaded || !node) return;
      const saved = memory.get(id);
      setScale?.(Math.max(0.5, saved?.zoom ?? 1));
      // Listen as soon as the viewport mounts. Native webviews can defer the
      // first frame while the reader is already navigating the document.
      let scrolled = false;
      const save = () => {
        scrolled = true;
        memory.put(id, {
          top: Math.round(node.scrollTop),
          left: Math.round(node.scrollLeft),
          zoom: scale?.(),
        });
      };
      node.addEventListener("scroll", save);
      const frame = requestAnimationFrame(() => {
        if (scrolled || !node.isConnected) return;
        node.scrollTop = saved?.top ?? 0;
        node.scrollLeft = saved?.left ?? 0;
      });
      onCleanup(() => {
        cancelAnimationFrame(frame);
        node.removeEventListener("scroll", save);
      });
    }),
  );
  if (scale)
    createEffect(
      on(
        scale,
        (zoom) => {
          if (ready()) memory?.put(key(), { ...memory.get(key()), zoom });
        },
        { defer: true },
      ),
    );
  return (element: HTMLDivElement) => {
    setViewport(element);
  };
}
