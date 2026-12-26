import { defineStore, storeToRefs } from "pinia";
import { computed, reactive, shallowRef, watch } from "vue";
import { gitOf, type Change, type Scope } from "../project/git-api";
import { useGitStore } from "../project/git-store";
import { useProjectStore } from "../project/project-store";
import type { Part } from "../git/publish-api";
import { hunksOf, type Line } from "./patch";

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
  /** The name of the scope. A commit can be older than those in the list. */
  const scopeName = shallowRef("");
  /** Lines where only the space changed are not shown as changed. */
  const ignoresSpace = shallowRef(false);
  /** Null when the project is not in Git. */
  const files = shallowRef<Change[] | null>([]);
  const isReady = shallowRef(false);
  const error = shallowRef<string | null>(null);
  const chosen = shallowRef<string | null>(null);
  /** Goes up with each look, because the same files can have other lines. */
  const looks = shallowRef(0);

  const active = computed(() => files.value?.find(({ path }) => path === chosen.value) ?? files.value?.[0] ?? null);

  /** Only while somebody looks at them. The app tells. */
  const isShown = shallowRef(false);
  async function look(): Promise<void> {
    const project = folder.value;
    const compared = scope.value;
    const isSame = () => project === folder.value && compared === scope.value;
    if (!project || !isShown.value) return;
    try {
      const found = await gitOf(project).changes(compared);
      if (!isSame()) return;
      await followParts(project);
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
  watch(scope, (scope) => {
    if (!scope) scopeName.value = "";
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

  function compare(next: Scope, name: string): void {
    if (JSON.stringify(next) !== JSON.stringify(scope.value)) scope.value = next;
    scopeName.value = next ? name : "";
  }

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
  /** With the old names, because a commit needs both. */
  const pickedPaths = computed(() => {
    const names = new Map(files.value?.map(({ path, from }) => [path, from]));
    return picked.value.flatMap((path) => [names.get(path) ?? [], path].flat());
  });

  // Of some files only a part is chosen.
  const byPart = reactive(new Map<string, Map<string, Part>>());
  const partsOf = (place: string) => byPart.get(place) ?? new Map<string, Part>();
  const partOf = (path: string) => partsOf(folder.value ?? "").get(path);
  const parts = computed(() => picked.value.flatMap((path) => partOf(path) ?? []));
  const isPartPicked = (path: string, hunk: number) => isPicked(path) && (partOf(path)?.hunks.includes(hunk) ?? true);

  /** What is chosen in a file now. All of it and nothing are not a part. */
  function choose(place: string, path: string, patch: string, hunks: number[]): void {
    const count = hunksOf(patch).length;
    const parts = new Map(partsOf(place));
    if (hunks.length > 0 && hunks.length < count) parts.set(path, { path, patch, hunks });
    else parts.delete(path);
    byPart.set(place, parts);
    const out = new Set(leftOut.get(place));
    // Without hunks it is as in the last commit, and its next changes are new.
    if (hunks.length === 0 && count > 0) out.add(path);
    else out.delete(path);
    leftOut.set(place, out);
  }

  function pickPart(path: string, patch: string, hunk: number): void {
    const place = folder.value;
    if (!place) return;
    if (partOf(path) && partOf(path)?.patch !== patch) follow(place, path, patch);
    const all = hunksOf(patch).map((_, i) => i);
    const chosen = all.filter((i) => isPartPicked(path, i) !== (i === hunk));
    choose(place, path, patch, chosen);
  }

  /** Keeps the chosen hunks of a file that changed. One that is new is not chosen, because the user has not seen it. */
  function follow(place: string, path: string, patch: string): void {
    const part = partsOf(place).get(path);
    if (!part || part.patch === patch) return;
    const before = hunksOf(part.patch);
    const wanted = part.hunks.map((hunk) => before[hunk]);
    const hunks = hunksOf(patch).flatMap((text, i) => {
      const found = wanted.indexOf(text);
      if (found < 0) return [];
      wanted.splice(found, 1);
      return [i];
    });
    choose(place, path, patch, hunks);
  }

  async function followParts(place: string): Promise<void> {
    for (const path of partsOf(place).keys()) follow(place, path, await gitOf(place).patch({ path }));
  }

  /** Without a path, all of them. */
  function pick(path?: string): void {
    const place = folder.value;
    if (!place) return;
    const out = new Set(leftOut.get(place));
    if (path) {
      const parts = new Map(partsOf(place));
      // From a part to the whole file, and from there to nothing.
      if (parts.delete(path)) byPart.set(place, parts);
      else if (!out.delete(path)) out.add(path);
    } else {
      const isAll = picked.value.length === files.value?.length && parts.value.length === 0;
      byPart.delete(place);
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
    scopeName,
    compare,
    ignoresSpace,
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
    pickedPaths,
    pick,
    parts,
    partOf,
    isPartPicked,
    pickPart,
    comments,
    comment,
    takeComments,
  };
});
