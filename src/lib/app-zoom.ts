import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";

/**
 * How many pixels of the window one pixel of the page is. What Rust or the system places in the
 * window, such as a page of the web or a dropped file, has to be converted with it.
 */
export let appZoom = 1;

/** Zooms the webview itself, so that text, icons and spaces all grow alike. */
export async function applyZoom(percent: number): Promise<void> {
  if (!isTauri()) return;
  await getCurrentWebview().setZoom(percent / 100);
  appZoom = percent / 100;
  // For what has to keep its size in the window, such as the room of the window buttons.
  document.documentElement.style.setProperty("--app-zoom", String(appZoom));
}
