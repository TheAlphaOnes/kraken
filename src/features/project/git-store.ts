import { defineStore, storeToRefs } from "pinia";
import { shallowRef, watch } from "vue";
import { gitOf, type Head } from "./git-api";
import { useProjectStore } from "./project-store";

/** The branch of the folder where the open chat works. */
export const useGitStore = defineStore("git", () => {
  const { folder, revision } = storeToRefs(useProjectStore());
  /** Null when the folder is not in Git, or before it is known. */
  const head = shallowRef<Head | null>(null);

  async function look(): Promise<void> {
    const place = folder.value;
    if (!place) return;
    // A view that needs Git tells what is wrong with it. This only names the branch.
    const found = await gitOf(place)
      .head()
      .catch((reason) => {
        console.error("Could not read the branch.", reason);
        return null;
      });
    if (place === folder.value) head.value = found;
  }

  watch(folder, () => (head.value = null), { flush: "sync" });
  watch([folder, revision], look, { immediate: true });
  // A program outside can change the branch of a worktree without a change in its files.
  window.addEventListener("focus", () => void look());

  return { head, look };
});
