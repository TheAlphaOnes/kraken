import { defineStore } from "pinia";
import { computed, shallowRef, watch } from "vue";
import { useProjectStore } from "../project/project-store";

/** Whose pull requests, issues and runs the GitHub view lists: those of the open project, until the user chooses. */
export const useFocusStore = defineStore("githubFocus", () => {
  const projects = useProjectStore();
  /** Undefined until the user chooses, and null for all. */
  const chosen = shallowRef<string | null | undefined>();
  // Another project in front is what the user works on now, so an earlier choice no longer fits.
  watch(
    () => projects.openPath,
    () => (chosen.value = undefined),
  );

  /** Null for all projects, as in a chat without a project. */
  const project = computed(() => {
    const path = chosen.value === undefined ? projects.openPath : chosen.value;
    return projects.projects.find((known) => known.path === path && !known.isMissing) ?? null;
  });

  return { project, choose: (path: string | null) => (chosen.value = path) };
});
