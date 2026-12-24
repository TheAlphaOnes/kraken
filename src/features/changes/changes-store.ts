import { defineStore, storeToRefs } from "pinia";
import { computed, reactive, shallowRef, watch } from "vue";
import { gitOf, type Change, type Scope } from "../project/git-api";
import { useGitStore } from "../project/git-store";
import { useProjectStore } from "../project/project-store";
import type { Line } from "./patch";

/** What the user says about one line. It waits until they send all of them. */
export interface Comment {
  id: string;
  path: string;
  line: Pick<Line, "kind" | "number" | "text">;
  text: string;
}

/** What changed in the folder of the open chat since its last commit. */
export const useChangesStore = defineStore("changes", () => {
  const { folder, revision } = storeToRefs(useProjectStore());
  const git = useGitStore();

  /** What the files are compared with. Only those since the last commit can be committed. */
  const scope = shallowRef<Scope>(null);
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
    const project = folder.value;
    const compared = scope.value;
    const isSame = () => project === folder.value && compared === scope.value;
    if (!project || !isShown.value) return;
    try {
      const found = await gitOf(project).changes(compared);
      if (!isSame()) return;
      files.value = found;
      error.value = null;
      looks.value++;
    } catch (reason) {
      if (isSame()) error.value = String(reason);
    }
    isReady.value = true;
  }
  // A commit changes no file, and its folder is not always the one that is watched.
  watch([isShown, revision, () => git.head?.commit], look);
  watch(scope, () => {
    files.value = [];
    isReady.value = false;
    void look();
  });
  watch(folder, () => {
    scope.value = null;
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

  /** The files that the user leaves out of the next commit. New ones are in it. */
  const leftOut = reactive(new Map<string, Set<string>>());
  const isPicked = (path: string) => !leftOut.get(folder.value ?? "")?.has(path);
  const picked = computed(() => (scope.value ? [] : (files.value ?? []).map(({ path }) => path).filter(isPicked)));

  /** Without a path, all of them. */
  function pick(path?: string): void {
    const place = folder.value;
    if (!place) return;
    const out = new Set(leftOut.get(place));
    if (path) {
      if (!out.delete(path)) out.add(path);
    } else {
      const isAll = picked.value.length === files.value?.length;
      out.clear();
      if (isAll) files.value?.forEach((file) => out.add(file.path));
    }
    leftOut.set(place, out);
  }

  const byProject = reactive(new Map<string, Comment[]>());
  const comments = computed(() => byProject.get(folder.value ?? "") ?? []);
  const setComments = (next: Comment[]) => folder.value && byProject.set(folder.value, next);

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

  return {
    scope,
    files,
    isReady,
    error,
    active,
    chosen,
    looks,
    isShown,
    look,
    step,
    isPicked,
    picked,
    pick,
    comments,
    comment,
    takeComments,
  };
});
