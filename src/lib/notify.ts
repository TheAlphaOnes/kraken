import { invoke } from "@tauri-apps/api/core";
import { useSettingsStore } from "./settings";

/** Tells the user something while another app is in front. Rust knows which one is. */
export async function notify(title: string, body: string): Promise<void> {
  if (!useSettingsStore().notifies) return;
  // The chat shows the same, so a system that refuses only gets a line in the log.
  await invoke("notify", { title, body }).catch((reason) => console.error("Could not notify.", reason));
}
