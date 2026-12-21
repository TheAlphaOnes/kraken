import { defineStore } from "pinia";
import { shallowRef } from "vue";

/** What the left sidebar shows, shared by the list and its footer. */
export const useSidebarStore = defineStore("sidebar", () => {
  /** The list shows the archived sessions instead of the active ones. */
  const showArchived = shallowRef(false);
  return { showArchived };
});
