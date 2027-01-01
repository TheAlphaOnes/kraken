import { defineStore } from "pinia";
import { shallowRef } from "vue";
import { Chat, Bell, Code, Gear, Globe, Keyboard, Microphone, Palette, Users } from "reicon-vue";

/** The pages of the settings, in the order of the list beside them. */
export const PAGES = [
  { id: "general", label: "General", icon: Gear },
  { id: "look", label: "Appearance", icon: Palette },
  { id: "agents", label: "Agents", icon: Users },
  { id: "chats", label: "Chats", icon: Chat },
  { id: "notifications", label: "Notifications", icon: Bell },
  { id: "voice", label: "Voice", icon: Microphone },
  { id: "editor", label: "Editor and terminal", icon: Code },
  { id: "web", label: "Web", icon: Globe },
  { id: "keys", label: "Shortcuts", icon: Keyboard },
] as const;
export type PageId = (typeof PAGES)[number]["id"];

/** Which page is open. Shared, so that what leads to the settings can open the right one. */
export const useSettingsPageStore = defineStore("settings-page", () => {
  const page = shallowRef<PageId>("general");
  return { page };
});
