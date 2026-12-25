import { defineStore, storeToRefs } from "pinia";
import { shallowRef, watch } from "vue";
import { gitOf, sumOf, type Head, type LineSum } from "./git-api";
import { useProjectStore } from "./project-store";

interface Written extends LineSum {
  files: number;
}

/** The branch of the folder where the open chat works. */
export const useGitStore = defineStore("git", () => {
  const { folder, revision } = storeToRefs(useProjectStore());
  /** Null when the folder is not in Git, or before it is known. */
  const head = shallowRef<Head | null>(null);

  /** What is not committed. Null while that is not known. */
  const written = shallowRef<Written | null>(null);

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
    if (place !== folder.value) return;
    head.value = found;
    void count();
  }

  let isCounting = false;
  let hasToCount = false;
  /** One at a time, because an agent can write faster than a large repository is read. */
  async function count(): Promise<void> {
    hasToCount = true;
    if (isCounting) return;
    isCounting = true;
    while (hasToCount) {
      hasToCount = false;
      const place = folder.value;
      if (!place) break;
      const changes = await gitOf(place)
        .changes()
        .catch((reason) => {
          console.error("Could not count what changed.", reason);
          return null;
        });
      if (place === folder.value) written.value = changes && { files: changes.length, ...sumOf(changes) };
    }
    isCounting = false;
  }

  watch(
    folder,
    () => {
      head.value = null;
      written.value = null;
    },
    { flush: "sync" },
  );
  watch([folder, revision], look, { immediate: true });
  // A program outside can change the branch of a worktree without a change in its files.
  window.addEventListener("focus", () => void look());

  return { head, written, look };
});
