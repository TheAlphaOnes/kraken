import { Channel, invoke } from "@tauri-apps/api/core";
import type { AgentEvent, Approval, Choice, LimitWindow } from "../conversation";
import type { AgentListing, AppReply, BackgroundTask, Offer, PastSession, RetiredSubagent, Said } from "./agent";

/** The typed edge to `src-tauri/src/agents`. Keep in step with `protocol.rs`. */

export interface Prompt {
  text: string;
  /** `data` is base64. */
  images: { mediaType: string; data: string }[];
  /** The ids of the skills to use. The text also holds them, as `$id`. */
  skills: string[];
  /** A command of the agent, without the slash. The text is what follows it. */
  command: string | null;
  model: string | null;
  effort: string | null;
  mode: string | null;
  /** The mode asks nothing. */
  isRisky: boolean;
  /** The agent draws the architecture before it builds. */
  drawsFirst?: boolean;
  /** The user lets agents use the simulator of this computer. */
  usesSimulator?: boolean;
}

export type LocalEvent =
  | Exclude<AgentEvent, { type: "approval" }>
  | ({ type: "approval" } & Omit<Approval, "answer">)
  /** All background tasks. `of` is the subagent of another agent that they belong to. */
  | { type: "tasks"; of?: string; tasks: Omit<BackgroundTask, "source" | "stop" | "output" | "follow">[] }
  /** The browser of the chat is open. Its picture comes from this port. */
  | { type: "browser"; port: number }
  /** The agent uses a tool of the app. `appAnswer` tells it the result. */
  | { type: "appCall"; id: string; tool: string; arguments: Record<string, unknown> }
  /** The agent works although nobody asked. This has an end of its own. */
  | { type: "woke" }
  | { type: "done" }
  | { type: "failed"; message: string }
  /** The program is gone. */
  | { type: "exited"; message: string };

/** An agent that the user added. */
export interface AddedAgent {
  id: string;
  name: string;
  command: string;
  icon: string | null;
}

/** Another account of the user for an agent of the app. */
export interface Account {
  /** The id of the agent, then `@` and that of the account. */
  id: string;
  name: string;
}

/** One of the public list of agents. */
export interface RegistryAgent {
  id: string;
  name: string;
  description: string;
  website: string | null;
  /** Its program is not on this computer, and is not downloaded. */
  needsInstall: boolean;
  isAdded: boolean;
  /** Added before, and there is a newer version. */
  hasUpdate: boolean;
}

export interface CustomAgent {
  name: string;
  program: string;
  args: string[];
  environment: [name: string, value: string][];
}

export interface Limits {
  /** Such as "pro". */
  plan: string | null;
  /** Empty when the account has none. */
  windows: LimitWindow[];
}

/** A day of the user, in the time zone of this computer. */
export interface Day {
  /** Such as "2026-12-24". */
  date: string;
  /** Its midnight, in milliseconds. */
  start: number;
  /** How many days before today. */
  ago: number;
}

export interface Tokens {
  /** Read for the first time. */
  input: number;
  /** Read again, for a small part of the price. */
  cached: number;
  output: number;
}

/** What one model used on one day. */
export interface Spent extends Tokens {
  /** The position in the days that were asked for. */
  day: number;
  model: string;
}

export const agentApi = {
  /** A name for a chat, from what was said in it. */
  writeTitle: (project: string, agent: string, said: string) =>
    invoke<string>("agent_write_title", { project, agent, said }),
  added: () => invoke<AddedAgent[]>("agent_added"),
  registry: () => invoke<RegistryAgent[]>("agent_registry"),
  /** The logos, by the id of the agent. */
  registryIcons: () => invoke<Record<string, string>>("agent_registry_icons"),
  /** Those from before, at once and without the network. */
  keptIcons: () => invoke<Record<string, string>>("agent_registry_kept_icons"),
  /** Rust asks the user first. False when they changed their mind. */
  add: (agent: CustomAgent) => invoke<boolean>("agent_add", { ...agent }),
  addListed: (agent: string) => invoke<boolean>("agent_add_listed", { agent }),
  remove: (agent: string) => invoke<void>("agent_remove", { agent }),
  accounts: () => invoke<Account[]>("agent_accounts"),
  addAccount: (agent: string, name: string) => invoke<void>("agent_add_account", { agent, name }),
  /** Signs out, and moves its folder to the Trash. */
  removeAccount: (account: string) => invoke<void>("agent_remove_account", { account }),
  listing: (project: string, agent: string) => invoke<AgentListing>("agent_listing", { project, agent }),
  signIn: (project: string, agent: string, method: string) => invoke<void>("agent_sign_in", { project, agent, method }),
  offer: (project: string, agent: string) => invoke<Offer>("agent_offer", { project, agent }),
  /** Null when the agent does not tell. */
  limits: (project: string, agent: string) => invoke<Limits | null>("agent_limits", { project, agent }),
  /** Null when the agent keeps no counts. The last day is today. */
  history: (project: string, agent: string, days: Day[]) =>
    invoke<Spent[] | null>("agent_history", { project, agent, days }),
  pastSessions: (project: string, agent: string) => invoke<PastSession[]>("agent_past_sessions", { project, agent }),
  recall: (project: string, agent: string, session: string) =>
    invoke<Said[]>("agent_recall", { project, agent, session }),
  /**
   * `earlier` is the id of a session to go on with. `others` are the ids of the
   * agents that may work for it, and `retired` those that did so before.
   */
  open: (
    project: string,
    agent: string,
    credits: boolean,
    earlier: string | null,
    isCopy: boolean,
    others: string[],
    retired: RetiredSubagent[],
    onEvent: (event: LocalEvent) => void,
  ) =>
    invoke<number>("agent_open", {
      project,
      agent,
      credits,
      earlier,
      isCopy,
      others,
      retired,
      events: new Channel<LocalEvent>(onEvent),
    }),
  prompt: (id: number, prompt: Prompt) => invoke<void>("agent_prompt", { id, prompt }),
  /** False when the agent has to stop before it reads another message. */
  steer: (id: number, prompt: Prompt) => invoke<boolean>("agent_steer", { id, prompt }),
  /** `later` is how many messages came after it. False when the agent cannot give it back. */
  takeBack: (id: number, later: number) => invoke<boolean>("agent_take_back", { id, later }),
  assign: (id: number, agent: string, title: string, earlier: string | undefined, prompt: Prompt) =>
    invoke<void>("agent_assign", { id, agent, title, earlier, prompt }),
  /** `title` is what the user sees. False when the subagent does not work now. */
  writeToSubagent: (id: number, subagent: string, title: string, prompt: Prompt) =>
    invoke<boolean>("agent_write_to_subagent", { id, subagent, title, prompt }),
  appAnswer: (id: number, call: string, text: string, failed: boolean, pictures: AppReply["pictures"] = []) =>
    invoke<void>("agent_app_answer", { id, call, text, failed, pictures }),
  answer: (id: number, approval: string, choice: Choice) => invoke<void>("agent_answer", { id, approval, choice }),
  stop: (id: number) => invoke<void>("agent_stop", { id }),
  /** Rejects when the agent cannot stop one alone. */
  stopSubagent: (id: number, subagent: string) => invoke<void>("agent_stop_subagent", { id, subagent }),
  stopTask: (id: number, of: string | undefined, task: string) => invoke<void>("agent_stop_task", { id, of, task }),
  taskOutput: (id: number, of: string | undefined, task: string) =>
    invoke<string>("agent_task_output", { id, of, task }),
  close: (id: number) => invoke<void>("agent_close", { id }),
};
