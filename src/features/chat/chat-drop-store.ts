import { defineStore } from "pinia";
import { shallowRef } from "vue";
import type { Mention } from "./conversation";

/** A chat that the user drags from the left sidebar into a message box, to tag it there. */
export const useChatDropStore = defineStore("chat-drop", () => {
  /** The chat whose message box would take it now. */
  const over = shallowRef<string | null>(null);
  /** Its message box puts it in. */
  const dropped = shallowRef<{ onto: string; mention: Mention } | null>(null);

  return { over, dropped };
});
