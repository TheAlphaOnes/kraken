import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** Mirrors `src-tauri/src/themes.rs`. */
export const themesApi = {
  /** The text of the app's own themes file, or null when there is none. */
  read: () => invoke<string | null>("themes_read"),
  write: (text: string) => invoke<void>("themes_write", { text }),
  /** Asks for a theme file. Null after a cancel. */
  load: () => invoke<{ name: string; text: string } | null>("themes_load"),
  onChange: (handler: () => void) => listen("themes-changed", handler),
};
