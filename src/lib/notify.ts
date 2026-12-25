import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useSettingsStore } from "./settings";

const show = (title: string, body: string, chat: string | null) =>
  invoke<void>("notify", { title, body, hasSound: useSettingsStore().notifiesWithSound, chat });

/** Tells the user something while another app is in front. Rust knows which one is. A click opens the chat. */
export async function notify(about: "answer" | "end", title: string, chat: { id: string; title: string }) {
  const settings = useSettingsStore();
  if (about === "answer" ? !settings.notifiesOfAnswers : !settings.notifiesOfEnds) return;
  // The chat shows the same, so a system that refuses only gets a line in the log.
  await show(title, chat.title, chat.id).catch((reason) => console.error("Could not notify.", reason));
}

/** One to see whether the system shows them. Throws when it refuses. */
export const testNotification = () => show("Claude is done", "This is a test from the settings.", null);

/** Opens the page of the system where the user allows them. */
export const openNotificationSettings = () => invoke<void>("notify_settings");

/** `handler` gets the id of the chat that the user clicked. A test has none. */
export const onNotificationOpened = (handler: (chat: string | null) => void) =>
  listen<string | null>("notification-opened", ({ payload }) => handler(payload));

/** The number on the icon of the app. */
export const showCount = (count: number) =>
  invoke<void>("notify_count", { count }).catch((reason) => console.error("Could not show the number.", reason));
