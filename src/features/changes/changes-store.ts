import { defineStore, storeToRefs } from "pinia";
import { computed, reactive, shallowRef, watch } from "vue";
import { gitOf, type Change } from "../project/git-api";
import { useProjectStore } from "../project/project-store";
import type { Line } from "./patch";

/** What the user says about one line. It waits until they send all of them. */
export interface Comment {
  id: string;
  path: string;
  line: Pick<Line, "kind" | "number" | "text">;
  text: string;
}

/** What changed in the open project since its last commit. */
export const useChangesStore = defineStore("changes", () => {
  const { openPath, revision } = storeToRefs(useProjectStore());

  /** Null when the project is not in Git. */
  const files = shallowRef<Change[] | null>([]);
  const isReady = shallowRef(false);
  const error = shallowRef<string | null>(null);
  const chosen = shallowRef<string | null>(null);
  /** Goes up with each look, because the same files can have other lines. */
  const looks = shallowRef(0);

  const active = computed(() => files.value?.find(({ path }) => path === chosen.value) ?? files.value?.[0] ?? null);

  /** Only while somebody looks at them. */
  const isShown = shallowRef(false);
  async function look(): Promise<void> {
    const project = openPath.value;
    if (!project || !isShown.value) return;
    try {
      const found = await gitOf(project).changes();
      if (project !== openPath.value) return;
      files.value = found;
      error.value = null;
      looks.value++;
    } catch (reason) {
      if (project === openPath.value) error.value = String(reason);
    }
    isReady.value = true;
  }
  watch([isShown, revision], look);
  watch(openPath, () => {
    files.value = [];
    isReady.value = false;
    void look();
  });

  /** Goes to the next file, or to the one before. */
  function step(by: number): void {
    const { length } = files.value ?? [];
    if (!length || !active.value) return;
    chosen.value = files.value![(files.value!.indexOf(active.value) + by + length) % length].path;
  }

  const byProject = reactive(new Map<string, Comment[]>());
  const comments = computed(() => byProject.get(openPath.value ?? "") ?? []);
  const setComments = (next: Comment[]) => openPath.value && byProject.set(openPath.value, next);

  /** Without words, there is no comment. */
  function comment(path: string, { kind, number, text: code }: Comment["line"], text: string, id?: string): void {
    const others = comments.value.filter((other) => other.id !== id);
    if (!text) return void setComments(others);
    const written = { id: id ?? crypto.randomUUID(), path, line: { kind, number, text: code }, text };
    setComments(id ? comments.value.map((other) => (other.id === id ? written : other)) : [...others, written]);
  }

  function takeComments(): Comment[] {
    const taken = comments.value;
    setComments([]);
    return taken;
  }

  return { files, isReady, error, active, chosen, looks, isShown, look, step, comments, comment, takeComments };
});
