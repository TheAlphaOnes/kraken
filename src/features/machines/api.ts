import { invoke } from "@tauri-apps/api/core";

/** Mirrors `src-tauri/src/machines`. */

/** Another computer of the user, paired with hop. */
export interface Machine {
  name: string;
  address: string;
  user: string;
}

export interface MachineState {
  name: string;
  online: boolean;
  /** What agents of this computer may do there. Only with `full` can a chat work there. */
  mode: "read-only" | "sandbox" | "host" | "full" | null;
  /** Why it is not online. */
  error: string | null;
}

/** One that the app knows. */
export interface AgentThere {
  id: string;
  name: string;
  state: "ready" | "signedOut" | "missing";
  /** Signs in to it, or installs it. For a terminal there. */
  command: string | null;
}

export interface About {
  system: string;
  arch: string;
  /** The version of hop. */
  hop: string;
  mode: string;
  /** The one that it shares. */
  folder: string;
  cores: number | null;
  /** In bytes. */
  memory: number | null;
  /** Empty without full access. */
  agents: AgentThere[];
}

export interface Job {
  id: string;
  command: string;
  started: string;
  folder: string;
}

/** What did not go as expected while files came or went. */
export interface Brought {
  /** Both sides changed them, and the file of the user stays. */
  kept: string[];
  /** Too large, so they are only on the machine. */
  large: string[];
  /** Has the commits of the agent, when there are new ones on both sides. */
  branch: string | null;
}

export const machineApi = {
  list: () => invoke<{ isInstalled: boolean; machines: Machine[] }>("machine_list"),
  /** Takes some seconds when one does not answer. */
  states: () => invoke<MachineState[]>("machine_states"),
  look: (machine: string) => invoke<About>("machine_look", { machine }),
  add: (code: string, name: string) => invoke<void>("machine_add", { code, name }),
  rename: (machine: string, name: string) => invoke<void>("machine_rename", { machine, name }),
  remove: (machine: string) => invoke<void>("machine_remove", { machine }),
  jobs: (machine: string) => invoke<Job[]>("machine_jobs", { machine }),
  stopJob: (machine: string, job: string) => invoke<void>("machine_stop_job", { machine, job }),
  places: () => invoke<{ folder: string; machine: string }[]>("machine_places"),
  place: (project: string, worktree: string, machine: string) =>
    invoke<Brought>("machine_place", { project, worktree, machine }),
  leave: (worktree: string, force: boolean) => invoke<Brought>("machine_leave", { worktree, force }),
  send: (worktree: string) => invoke<Brought>("machine_send", { worktree }),
  bring: (worktree: string) => invoke<Brought>("machine_bring", { worktree }),
  give: (worktree: string, path: string) => invoke<string>("machine_give", { worktree, path }),
};
