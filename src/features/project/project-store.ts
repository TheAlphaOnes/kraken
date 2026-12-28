import { defineStore } from "pinia";
import { computed, shallowRef, watch } from "vue";
import { filesOf, projectApi, type ProjectInfo, type Starts } from "./api";

/**
 * The folders that the user opened, and the one in front. Everything else that
 * belongs to a project names it by its path.
 */
export const useProjectStore = defineStore("project", () => {
  /** With the home. */
  const places = shallowRef<ProjectInfo[]>([]);
  /** The folders that the user opened. */
  const projects = computed(() => places.value.filter(({ isHome }) => !isHome));
  /** Where the chats without a project work. For Rust, it is a project like the others. */
  const home = computed(() => places.value.find(({ isHome }) => isHome) ?? null);
  const openPath = shallowRef<string | null>(null);
  /** The worktree of the open chat. Null when it works in the folder of the project. */
  const worktree = shallowRef<string | null>(null);
  /** Where the files, the terminals and the agent of the open chat are. */
  const folder = computed(() => worktree.value ?? openPath.value);
  /** False until the list from last time is there. */
  const isReady = shallowRef(false);
  const error = shallowRef<string | null>(null);
  /** Goes up when files in the open project or its worktree change, whoever changed them. */
  const revision = shallowRef(0);

  /** What starts in the open folder together with an agent. Null when the user trusts it. */
  const doubts = shallowRef<Starts[] | null>(null);
  watch(
    folder,
    async (place) => {
      doubts.value = null;
      if (!place) return;
      // Rust starts no agent there in any case. This only asks.
      const found = await projectApi.doubts(place).catch((reason) => ((error.value = String(reason)), null));
      if (place === folder.value) doubts.value = found;
    },
    { immediate: true },
  );

  /** Agents may start in the open folder from now on. */
  async function trust(): Promise<void> {
    const place = folder.value;
    if (!place) return;
    await projectApi.trust(place);
    if (place === folder.value) doubts.value = null;
  }

  const project = computed(() => places.value.find(({ path }) => path === openPath.value) ?? null);

  async function attempt(action: () => Promise<void>): Promise<void> {
    error.value = null;
    try {
      await action();
    } catch (reason) {
      error.value = String(reason);
    }
  }

  /** Puts a project in front. */
  function open(path: string): Promise<void> {
    return attempt(async () => {
      if (path === openPath.value) return;
      await projectApi.open(path);
      openPath.value = path;
    });
  }

  /** Asks for a folder and opens it. Returns its path, or null when the user chose none. */
  async function choose(): Promise<string | null> {
    let path: string | null = null;
    await attempt(async () => {
      const chosen = await projectApi.choose();
      if (!chosen) return;
      await refresh();
      await open(chosen.path);
      path = chosen.path;
    });
    return path;
  }

  /** The page to start a new project is open. */
  const isBeginning = shallowRef(false);

  /** Makes the folder of a new project and opens it. Returns its path. */
  async function begin(place: string, name: string, withGit: boolean): Promise<string> {
    const { project, problem } = await projectApi.begin(place, name, withGit);
    await refresh();
    await open(project.path);
    if (problem) error.value = `The project is there, but Git did not start in it. ${problem}`;
    return project.path;
  }

  /** The page to clone a repository is open. */
  const isCloning = shallowRef(false);

  /** Reads the list again, after a clone added a project. */
  async function refresh(): Promise<void> {
    places.value = (await projectApi.list()).projects;
  }

  /** Takes a project out of the list. Its folder stays as it is. */
  function remove(path: string): Promise<void> {
    return attempt(async () => {
      await projectApi.remove(path);
      places.value = places.value.filter((other) => other.path !== path);
      if (openPath.value !== path) return;
      openPath.value = null;
      const next = projects.value.find(({ isMissing }) => !isMissing);
      if (next) await open(next.path);
    });
  }

  watch([openPath, worktree], ([, worktree]) => {
    // It fails when the folder is gone, which the chat tells with a way out.
    projectApi.enter(worktree).catch((reason) => console.warn("Could not watch the worktree.", reason));
  });

  /** After the folder of the worktree was made again. */
  async function enterAgain(): Promise<void> {
    await projectApi.enter(worktree.value);
    revision.value++;
  }

  let files: { project: string; revision: number; list: Promise<string[]> } | null = null;

  /** Every file that Git does not ignore. Read again only after a change. */
  function listFiles(): Promise<string[]> {
    const path = folder.value;
    if (!path) return Promise.resolve([]);
    if (files?.project !== path || files.revision !== revision.value) {
      files = { project: path, revision: revision.value, list: filesOf(path).all() };
    }
    return files.list;
  }

  void attempt(async () => {
    const list = await projectApi.list();
    places.value = list.projects;
    openPath.value = list.open;
    error.value = list.problem;
  }).finally(() => (isReady.value = true));
  projectApi
    .onChange((path) => {
      if (path === openPath.value || path === folder.value) revision.value++;
    })
    .catch((reason) => (error.value = String(reason)));

  return {
    places,
    projects,
    home,
    project,
    openPath,
    worktree,
    folder,
    isReady,
    error,
    revision,
    doubts,
    trust,
    isBeginning,
    begin,
    isCloning,
    open,
    choose,
    refresh,
    remove,
    listFiles,
    enterAgain,
  };
});

/** Puts files whose name matches before files whose folder matches. */
export function searchFiles(paths: readonly string[], query: string, limit: number): string[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const score = (path: string): number => {
    const lower = path.toLowerCase();
    if (!words.every((word) => lower.includes(word))) return -1;
    const name = baseName(lower);
    if (name.startsWith(words[0])) return 0;
    return words.every((word) => name.includes(word)) ? 1 : 2;
  };
  return paths
    .map((path) => ({ path, score: score(path) }))
    .filter((match) => match.score >= 0)
    .sort((a, b) => a.score - b.score || a.path.length - b.path.length)
    .slice(0, limit)
    .map(({ path }) => path);
}

export function baseName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

export function parentFolder(path: string): string {
  return path.slice(0, Math.max(0, path.lastIndexOf("/")));
}
