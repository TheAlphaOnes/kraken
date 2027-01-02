import { onMounted, onScopeDispose, readonly, shallowRef, type Ref } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { appZoom } from "./app-zoom";
import { isWindows } from "./platform";

const PICTURE_TYPES: Readonly<Record<string, string>> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
};

/** A dropped picture, or null for any other file. */
export async function readDroppedPicture(path: string): Promise<File | null> {
  const name = path.split(/[\\/]/).pop() ?? path;
  const type = PICTURE_TYPES[name.split(".").pop()?.toLowerCase() ?? ""];
  if (!type) return null;
  return new File([await invoke<ArrayBuffer>("dropped_file_read", { path })], name, { type });
}

/** Those of the dropped paths that are folders. */
export const droppedFolders = (paths: string[]) => invoke<string[]>("dropped_folders", { paths });

/** Asks for a folder. Null after a cancel. */
export const chooseFolder = () => invoke<string | null>("folder_choose");

interface Point {
  x: number;
  y: number;
}

/**
 * Reports the paths of files dropped on an element. The system hands file
 * drops to the window, not to the page, so DOM drop events never come.
 */
export function useFileDrop(element: Readonly<Ref<HTMLElement | null>>, onDrop: (paths: string[], at: Point) => void) {
  const isOver = shallowRef(false);
  let stop: (() => void) | undefined;
  let isGone = false;

  /** Called physical, but only Windows gives pixels of the screen. The others give those of the window. */
  function inPage({ x, y }: Point): Point {
    const scale = isWindows ? window.devicePixelRatio : appZoom;
    return { x: x / scale, y: y / scale };
  }

  function contains(position: Point): boolean {
    // A hidden space of the right sidebar still has a place in the window.
    if (!element.value || getComputedStyle(element.value).visibility === "hidden") return false;
    const bounds = element.value.getBoundingClientRect();
    const { x, y } = inPage(position);
    return x >= bounds.left && x <= bounds.right && y >= bounds.top && y <= bounds.bottom;
  }

  onMounted(async () => {
    if (!isTauri()) return;
    const unlisten = await getCurrentWebview().onDragDropEvent(({ payload }) => {
      isOver.value = (payload.type === "enter" || payload.type === "over") && contains(payload.position);
      if (payload.type === "drop" && contains(payload.position)) onDrop(payload.paths, inPage(payload.position));
    });
    if (isGone) unlisten();
    else stop = unlisten;
  });
  onScopeDispose(() => {
    isGone = true;
    stop?.();
  });

  return { isOver: readonly(isOver) };
}
