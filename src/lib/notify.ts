import { invoke } from "@tauri-apps/api/core";
import { useSettingsStore } from "./settings";

const show = (title: string, body: string, isTest: boolean) =>
  invoke<void>("notify", { title, body, hasSound: useSettingsStore().notifiesWithSound, isTest });

/** Tells the user something while another app is in front. Rust knows which one is. */
export async function notify(about: "answer" | "end", title: string, body: string): Promise<void> {
  const settings = useSettingsStore();
  if (about === "answer" ? !settings.notifiesOfAnswers : !settings.notifiesOfEnds) return;
  // The chat shows the same, so a system that refuses only gets a line in the log.
  await show(title, body, false).catch((reason) => console.error("Could not notify.", reason));
}

/** One to see whether the system shows them. Throws when it refuses. */
export const testNotification = () => show("Claude is done", "This is a test from the settings.", true);
