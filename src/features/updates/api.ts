import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";

export interface Update {
  version: string;
  /** Markdown, the text of the whole release. */
  notes: string;
  page: string;
  /** For this computer. Without one, the page has them all. */
  installer: { address: string; size: number } | null;
}

export const updatesApi = {
  /** Null when this is the newest version. */
  find: () => invoke<Update | null>("update_find"),
  /** In the browser of the user, which also downloads it. */
  open: (address: string) => openUrl(address),
};
