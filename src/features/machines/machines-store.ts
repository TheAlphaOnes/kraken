import { defineStore } from "pinia";
import { shallowReactive, shallowRef } from "vue";
import { machineApi, type About, type Brought, type Machine, type MachineState } from "./api";

/** What the settings show: the list, the page to add one, or the page of one. */
export type MachinePage = { type: "add" } | { type: "machine"; name: string } | null;

const SYSTEMS: Record<string, string> = { darwin: "macOS", linux: "Linux", windows: "Windows" };
export const systemName = (system: string): string => SYSTEMS[system] ?? system;
export const memoryText = (bytes: number): string => `${Math.round(bytes / 1024 ** 3)} GB`;

/** What it is, in one short line. */
export function factsOf({ system, cores, memory }: About): string {
  return [systemName(system), cores && `${cores} cores`, memory && memoryText(memory)].filter(Boolean).join(", ");
}

/** The other computers of the user, and which worktrees have their agent on one of them. */
export const useMachinesStore = defineStore("machines", () => {
  /** Null until it is known. */
  const isInstalled = shallowRef<boolean | null>(null);
  const machines = shallowRef<Machine[]>([]);
  const states = shallowReactive(new Map<string, MachineState>());
  /** What each one told about itself and its agents, the last time that it was asked. */
  const looks = shallowReactive(new Map<string, About>());
  const isAsking = shallowRef(false);
  /** Why the list is not there. */
  const error = shallowRef("");
  const page = shallowRef<MachinePage>(null);

  /** The machine of each worktree. */
  const places = shallowReactive(new Map<string, string>());
  /** Why the files of a worktree could not come or go. */
  const problems = shallowReactive(new Map<string, string>());
  /** What the user has to know about the files of a worktree. */
  const notes = shallowReactive(new Map<string, string[]>());

  async function loadPlaces(): Promise<void> {
    const known = await machineApi.places();
    places.clear();
    for (const { folder, machine } of known) places.set(folder, machine);
  }
  /** What asks for the machine of a chat waits for it. */
  const ready = loadPlaces().catch((reason) => console.error("Could not read which chats work on a machine.", reason));

  /** The project can be a folder in the worktree. */
  function machineOf(folder: string | undefined): string | undefined {
    if (!folder) return undefined;
    for (const [top, machine] of places) if (folder === top || folder.startsWith(`${top}/`)) return machine;
  }

  async function load(): Promise<void> {
    try {
      const listed = await machineApi.list();
      isInstalled.value = listed.isInstalled;
      machines.value = listed.machines;
      error.value = "";
    } catch (reason) {
      error.value = String(reason);
      return;
    }
    if (machines.value.length === 0 || isAsking.value) return;
    isAsking.value = true;
    try {
      const told = await machineApi.states();
      states.clear();
      for (const state of told) states.set(state.name, state);
    } catch (reason) {
      error.value = String(reason);
    } finally {
      isAsking.value = false;
    }
  }

  /** Takes some seconds. Rejects when it does not answer. */
  async function look(name: string): Promise<About> {
    const about = await machineApi.look(name);
    looks.set(name, about);
    return about;
  }

  /** In a few words. Empty while nobody knows. */
  function stateText(name: string): string {
    const state = states.get(name);
    if (!state) return isAsking.value ? "Looking for it…" : "";
    if (!state.online) return "Does not answer";
    return state.mode === "full" ? "Online" : "Online, without full access";
  }

  function tell(folder: string, { kept, large, branch }: Brought, machine: string): void {
    const told: string[] = [];
    if (kept.length > 0)
      told.push(`You and the agent changed the same lines in ${kept.join(", ")}. Your version stays, here and there.`);
    if (branch)
      told.push(`There are new commits here and on ${machine}. Those of the agent are in the branch “${branch}”.`);
    if (large.length > 0) told.push(`Only on ${machine}, because it is too large: ${large.join(", ")}.`);
    if (told.length > 0) notes.set(folder, told);
  }

  /** Runs it for a worktree on a machine, and does nothing for others. Rejects when it fails. */
  async function carry(folder: string | undefined, work: (folder: string) => Promise<Brought>): Promise<void> {
    await ready;
    const machine = machineOf(folder);
    if (!folder || !machine) return;
    try {
      tell(folder, await work(folder), machine);
      problems.delete(folder);
    } catch (reason) {
      problems.set(folder, String(reason));
      throw new Error(`The files do not reach ${machine}. ${String(reason)}`);
    }
  }

  /** What changed here goes to the machine. */
  const send = (folder?: string) => carry(folder, machineApi.send);
  /** What the agent did comes here. A failure stands beside the chat. */
  const bring = (folder?: string) =>
    carry(folder, machineApi.bring).catch((reason) => console.error("Could not bring the files here.", reason));

  /** The agent of this worktree works on the machine from now on. */
  async function place(project: string, folder: string, machine: string): Promise<void> {
    try {
      const brought = await machineApi.place(project, folder, machine);
      notes.delete(folder);
      problems.delete(folder);
      tell(folder, brought, machine);
    } finally {
      await loadPlaces();
    }
  }

  /** And here again. With `force`, also what is only there goes. */
  async function leave(folder: string, force = false): Promise<void> {
    const machine = machineOf(folder) ?? "";
    const brought = await machineApi.leave(folder, force);
    await loadPlaces();
    notes.delete(folder);
    problems.delete(folder);
    tell(folder, brought, machine);
  }

  /** The path there of something that a message names. */
  async function give(folder: string, path: string): Promise<string> {
    return machineOf(folder) ? machineApi.give(folder, path) : path;
  }

  async function rename(machine: string, name: string): Promise<void> {
    await machineApi.rename(machine, name);
    looks.delete(machine);
    await Promise.all([loadPlaces(), load()]);
  }

  async function remove(machine: string): Promise<void> {
    await machineApi.remove(machine);
    looks.delete(machine);
    await Promise.all([loadPlaces(), load()]);
  }

  return {
    isInstalled,
    machines,
    states,
    looks,
    isAsking,
    error,
    page,
    places,
    problems,
    notes,
    ready,
    machineOf,
    load,
    look,
    stateText,
    send,
    bring,
    place,
    leave,
    give,
    rename,
    remove,
  };
});
