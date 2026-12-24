import { Channel, invoke } from "@tauri-apps/api/core";
import type { AgentEvent, Approval, Choice } from "../conversation";
import type { AgentListing, Offer } from "./agent";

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
}

export type LocalEvent =
  | Exclude<AgentEvent, { type: "approval" }>
  | ({ type: "approval" } & Omit<Approval, "answer">)
  | { type: "done" }
  | { type: "failed"; message: string }
  /** The program is gone. */
  | { type: "exited"; message: string };

/** An agent that the user added. */
export interface AddedAgent {
  id: string;
  name: string;
  command: string;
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

export const agentApi = {
  added: () => invoke<AddedAgent[]>("agent_added"),
  registry: () => invoke<RegistryAgent[]>("agent_registry"),
  /** Rust asks the user first. False when they changed their mind. */
  add: (agent: CustomAgent) => invoke<boolean>("agent_add", { ...agent }),
  addListed: (agent: string) => invoke<boolean>("agent_add_listed", { agent }),
  remove: (agent: string) => invoke<void>("agent_remove", { agent }),
  listing: (project: string, agent: string) => invoke<AgentListing>("agent_listing", { project, agent }),
  signIn: (project: string, agent: string, method: string) => invoke<void>("agent_sign_in", { project, agent, method }),
  offer: (project: string, agent: string) => invoke<Offer>("agent_offer", { project, agent }),
  open: (project: string, agent: string, credits: boolean, onEvent: (event: LocalEvent) => void) =>
    invoke<number>("agent_open", {
      project,
      agent,
      credits,
      events: new Channel<LocalEvent>(onEvent),
    }),
  prompt: (id: number, prompt: Prompt) => invoke<void>("agent_prompt", { id, prompt }),
  answer: (id: number, approval: string, choice: Choice) => invoke<void>("agent_answer", { id, approval, choice }),
  stop: (id: number) => invoke<void>("agent_stop", { id }),
  close: (id: number) => invoke<void>("agent_close", { id }),
};
