import { invoke } from "@tauri-apps/api/core";

/** The typed edge to `src-tauri/src/performance`. */

/** `memory` is in bytes, `cpu` in percent of the whole processor. */
export interface Need {
  memory: number;
  cpu: number;
}

export interface AgentNeed extends Need {
  /** The number of its program, see `Connection.session`. */
  session: number;
  /** The name of a subagent from another agent. Null for the agent of the chat. */
  subagent: string | null;
}

export interface PerformanceNow {
  app: Need;
  agents: Need;
  terminals: Need;
  others: Need;
  eachAgent: AgentNeed[];
  /** `app` has only the program, without its window. */
  missesWindow: boolean;
  machineMemory: number;
  system: string;
  version: string;
}

/** The app, the agents, the terminals, the others. */
export type Parts = [number, number, number, number];

export interface Point {
  start: number;
  /** So many minutes were measured. None while the app was closed. */
  minutes: number;
  memory: Parts;
  peak: number;
  cpu: Parts;
  agents: number;
  freezes: number;
  /** In milliseconds. */
  longest: number;
}

export interface VersionSum {
  version: string;
  minutes: number;
  memory: number;
  app: number;
  peak: number;
  cpu: number;
  freezes: number;
  longest: number;
  /** How long its start takes, in milliseconds. */
  start: number | null;
}

export interface PerformanceHistory {
  points: Point[];
  step: number;
  total: VersionSum;
  versions: VersionSum[];
}

export const performanceApi = {
  now: () => invoke<PerformanceNow>("performance_now"),
  history: (hours: number) => invoke<PerformanceHistory>("performance_history", { hours }),
  freeze: (milliseconds: number) => invoke<void>("performance_freeze", { milliseconds }),
  forget: () => invoke<void>("performance_forget"),
};
