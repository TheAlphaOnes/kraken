import { defineStore, storeToRefs } from "pinia";
import { computed, shallowReactive, shallowRef, watch } from "vue";
import { isWindows } from "../../lib/platform";
import { themeRevision } from "../../lib/theme";
import { useProjectStore } from "../project/project-store";
import { terminalApi, type GridSize, type TerminalEvent } from "./api";
import { readTerminalTheme } from "./theme";

export interface TerminalTab {
  id: number;
  /** From the shell. It changes with what runs. */
  title: string;
  /** From the user. It stays. */
  name?: string;
  /** The path of its project or worktree, or null when it was opened without one. */
  project: string | null;
  /** The shell stopped before it was ready to use. */
  failed: boolean;
  /** The program rang the bell while another tab was shown. */
  wantsAttention: boolean;
}

/** For a shell that nobody looked at yet. The pane changes it. */
export const UNSEEN: GridSize = { cols: 100, rows: 30, cellWidth: 8, cellHeight: 16 };
const LOOK_EVERY = 2000;

export const titleOf = (tab: TerminalTab) => tab.name || tab.title.trim() || "Terminal";

/** The shells live in the Rust process, so their list outlives the view. */
export const useTerminalsStore = defineStore("terminals", () => {
  const tabs = shallowReactive(new Map<number, TerminalTab>());
  /** The terminal in front of each project. */
  const activeIds = shallowReactive(new Map<string | null, number | null>());
  const { folder } = storeToRefs(useProjectStore());
  const activeId = computed(() => activeIds.get(folder.value) ?? null);
  /** Those that the right sidebar shows. The center goes to another one. */
  const aside = shallowReactive(new Set<number>());
  const idsOf = (project: string | null) =>
    [...tabs.values()].filter((tab) => tab.project === project).map(({ id }) => id);
  /** The one that takes the place of another in the center. */
  function nextTo(project: string | null, id: number): number | null {
    const ids = idsOf(project);
    const index = ids.indexOf(id);
    const isFree = (other: number) => other !== id && !aside.has(other);
    return ids.slice(index).find(isFree) ?? ids.slice(0, index).reverse().find(isFree) ?? null;
  }
  const error = shallowRef<string | null>(null);
  /** The grid of the pane. A new shell starts at this size. */
  const gridSize = shallowRef<GridSize | null>(null);
  /** A busy terminal that waits for a yes before it closes. */
  const pendingClose = shallowRef<number | null>(null);
  /** A command that waits for a terminal of its own. The app shows the terminals for it. */
  const requested = shallowRef<string | null>(null);
  /** The background task that is in front of the terminals. Its own store has the rest. */
  const shownTask = shallowRef<string | null>(null);
  /** Events of a terminal that arrive before `open` has returned its id. */
  const early = new Map<number, TerminalEvent[]>();
  let loading: Promise<void> | null = null;

  function update(id: number, change: Partial<TerminalTab>): void {
    const tab = tabs.get(id);
    if (tab) tabs.set(id, { ...tab, ...change });
  }

  function add(id: number, title: string, project: string | null): void {
    tabs.set(id, { id, title, project, failed: false, wantsAttention: false });
    early.get(id)?.forEach(handleEvent);
    early.delete(id);
  }

  function handleEvent(event: TerminalEvent): void {
    if (!tabs.has(event.id)) {
      early.set(event.id, [...(early.get(event.id) ?? []), event]);
      return;
    }
    if (event.type === "title") update(event.id, { title: event.title });
    else if (event.type === "bell") {
      update(event.id, { wantsAttention: event.id !== activeId.value && !aside.has(event.id) });
      for (const [project, id] of running) if (id === event.id) failed.set(project, id);
    } else if (event.failed) update(event.id, { failed: true });
    else void close(event.id);
  }

  /** Connects to the terminals that are already running, for example after a reload. */
  function load(): Promise<void> {
    loading ??= (async () => {
      await terminalApi.onEvent(handleEvent);
      for (const { id, title, project } of await terminalApi.list()) {
        add(id, title, project);
        activeIds.set(project, id);
      }
    })();
    return loading;
  }

  watch(themeRevision, () => {
    for (const id of tabs.keys()) {
      terminalApi.setTheme(id, readTerminalTheme()).catch((reason) => (error.value = String(reason)));
    }
  });

  async function open(): Promise<void> {
    if (!gridSize.value) return;
    error.value = null;
    shownTask.value = null;
    const project = folder.value;
    try {
      const id = await terminalApi.open(project, gridSize.value, readTerminalTheme());
      add(id, "", project);
      if (tabs.has(id)) activate(id);
    } catch (reason) {
      error.value = String(reason);
    }
  }

  /** Opens a shell in the right sidebar. */
  async function openAside(): Promise<number> {
    await load();
    const project = folder.value;
    const id = await terminalApi.open(project, gridSize.value ?? UNSEEN, readTerminalTheme());
    add(id, "", project);
    if (tabs.has(id)) aside.add(id);
    return id;
  }

  function setAside(id: number): void {
    const tab = tabs.get(id);
    if (!tab) return;
    if (activeIds.get(tab.project) === id) activeIds.set(tab.project, nextTo(tab.project, id));
    aside.add(id);
  }

  /** Writes a command in a new terminal. The user reads it and presses Enter. */
  function request(command: string): void {
    requested.value = command;
  }

  async function openRequested(): Promise<void> {
    const command = requested.value;
    if (command === null) return;
    requested.value = null;
    await open();
    if (activeId.value !== null && !error.value)
      await terminalApi.input(activeId.value, { type: "text", text: command });
  }

  /** The commands that the app started, by their folder, as long as they run. */
  const running = shallowReactive(new Map<string, number>());
  /** Those that did not go well, until the user looks at them. */
  const failed = shallowReactive(new Map<string, number>());

  /** Runs a command in a new terminal of a folder, which can be behind another view. */
  async function run(project: string, command: string): Promise<void> {
    await load();
    const id = await terminalApi.open(project, gridSize.value ?? UNSEEN, readTerminalTheme());
    add(id, "", project);
    if (!activeIds.get(project)) activeIds.set(project, id);
    failed.delete(project);
    running.set(project, id);
    // Only the shell knows how it went, so it rings the bell after a failure.
    const text = isWindows ? command : `${command} || printf '\\a'`;
    await terminalApi.input(id, { type: "text", text: `${text}\r` });
    const timer = window.setInterval(async () => {
      // An error means that the terminal has ended.
      if (await terminalApi.isBusy(id).catch(() => false)) return;
      window.clearInterval(timer);
      if (running.get(project) === id) running.delete(project);
    }, LOOK_EVERY);
  }

  /** How many terminals run a program. One that has ended runs none. */
  async function countBusy(): Promise<number> {
    await load(); // Nobody can have opened their view yet.
    const busy = await Promise.all([...tabs.keys()].map((id) => terminalApi.isBusy(id).catch(() => false)));
    return busy.filter(Boolean).length;
  }

  /** Goes up when the app has to show the terminals. */
  const shows = shallowRef(0);
  function show(id: number): void {
    activate(id);
    for (const [project, other] of failed) if (other === id) failed.delete(project);
    shows.value++;
  }

  /** Without a name, it has the title of its shell again. */
  function rename(id: number, name: string): void {
    const tab = tabs.get(id);
    // Left as it was, so it keeps following the shell.
    if (tab && name !== titleOf(tab)) update(id, { name: name || undefined });
  }

  function activate(id: number): void {
    shownTask.value = null;
    aside.delete(id);
    activeIds.set(tabs.get(id)?.project ?? null, id);
    update(id, { wantsAttention: false });
  }

  function showTask(key: string): void {
    shownTask.value = key;
  }

  function hideTask(): void {
    shownTask.value = null;
  }

  /** Closes a terminal, or asks first when a program is still running in it. */
  async function requestClose(id: number): Promise<void> {
    // An error means that the terminal has ended, so there is nothing to lose.
    const isBusy = await terminalApi.isBusy(id).catch(() => false);
    if (isBusy) pendingClose.value = id;
    else await close(id);
  }

  async function close(id: number): Promise<void> {
    if (pendingClose.value === id) pendingClose.value = null;
    const tab = tabs.get(id);
    if (!tab) return;
    const next = nextTo(tab.project, id);
    tabs.delete(id);
    aside.delete(id);
    for (const [project, other] of failed) if (other === id) failed.delete(project);
    if (activeIds.get(tab.project) === id) activeIds.set(tab.project, next);
    try {
      await terminalApi.close(id);
    } catch (reason) {
      error.value = String(reason);
    }
  }

  return {
    /** Those of the open project. */
    tabs: computed(() => [...tabs.values()].filter(({ project }) => project === folder.value)),
    /** Those of them that the center can show. */
    inCenter: computed(() =>
      [...tabs.values()].filter(({ id, project }) => project === folder.value && !aside.has(id)),
    ),
    tabOf: (id: number) => tabs.get(id),
    aside,
    setAside,
    openAside,
    activeId,
    error,
    gridSize,
    pendingClose,
    requested,
    shownTask,
    request,
    openRequested,
    running,
    failed,
    countBusy,
    run,
    shows,
    show,
    load,
    open,
    rename,
    activate,
    showTask,
    hideTask,
    close,
    requestClose,
    /** For a project that leaves the list. */
    closeAll: async (project: string) => void (await Promise.all(idsOf(project).map(close))),
  };
});
