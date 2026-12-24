import { defineStore, storeToRefs } from "pinia";
import { computed, shallowReactive, shallowRef, watch } from "vue";
import { themeRevision } from "../../lib/theme";
import { useProjectStore } from "../project/project-store";
import { terminalApi, type GridSize, type TerminalEvent } from "./api";
import { readTerminalTheme } from "./theme";

export interface TerminalTab {
  id: number;
  title: string;
  /** The path of its project or worktree, or null when it was opened without one. */
  project: string | null;
  /** The shell stopped before it was ready to use. */
  failed: boolean;
  /** The program rang the bell while another tab was shown. */
  wantsAttention: boolean;
}

export const titleOf = (tab: TerminalTab) => tab.title.trim() || "Terminal";

/** The shells live in the Rust process, so their list outlives the view. */
export const useTerminalsStore = defineStore("terminals", () => {
  const tabs = shallowReactive(new Map<number, TerminalTab>());
  /** The terminal in front of each project. */
  const activeIds = shallowReactive(new Map<string | null, number | null>());
  const { folder } = storeToRefs(useProjectStore());
  const activeId = computed(() => activeIds.get(folder.value) ?? null);
  const idsOf = (project: string | null) =>
    [...tabs.values()].filter((tab) => tab.project === project).map(({ id }) => id);
  const error = shallowRef<string | null>(null);
  /** The grid of the pane. A new shell starts at this size. */
  const gridSize = shallowRef<GridSize | null>(null);
  /** A busy terminal that waits for a yes before it closes. */
  const pendingClose = shallowRef<number | null>(null);
  /** A command that waits for a terminal of its own. The app shows the terminals for it. */
  const requested = shallowRef<string | null>(null);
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
    else if (event.type === "bell") update(event.id, { wantsAttention: event.id !== activeId.value });
    else if (event.failed) update(event.id, { failed: true });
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
    const project = folder.value;
    try {
      const id = await terminalApi.open(project, gridSize.value, readTerminalTheme());
      add(id, "", project);
      if (tabs.has(id)) activate(id);
    } catch (reason) {
      error.value = String(reason);
    }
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

  function activate(id: number): void {
    activeIds.set(tabs.get(id)?.project ?? null, id);
    update(id, { wantsAttention: false });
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
    const ids = idsOf(tab.project);
    tabs.delete(id);
    if (activeIds.get(tab.project) === id) {
      const index = ids.indexOf(id);
      activeIds.set(tab.project, ids[index + 1] ?? ids[index - 1] ?? null);
    }
    try {
      await terminalApi.close(id);
    } catch (reason) {
      error.value = String(reason);
    }
  }

  return {
    /** Those of the open project. */
    tabs: computed(() => [...tabs.values()].filter(({ project }) => project === folder.value)),
    activeId,
    error,
    gridSize,
    pendingClose,
    requested,
    request,
    openRequested,
    load,
    open,
    activate,
    close,
    requestClose,
    /** For a project that leaves the list. */
    closeAll: async (project: string) => void (await Promise.all(idsOf(project).map(close))),
  };
});
