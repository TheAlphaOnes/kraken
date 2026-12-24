import { Channel, invoke } from "@tauri-apps/api/core";
import type { AgentEvent, Approval, Choice } from "../conversation";
import type { AgentState, Mode, Model, Offer } from "./agent";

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

export const agentApi = {
  state: (project: string, agent: string) => invoke<AgentState>("agent_state", { project, agent }),
  models: (project: string, agent: string) => invoke<Model[]>("agent_models", { project, agent }),
  modes: (project: string, agent: string) => invoke<Mode[]>("agent_modes", { project, agent }),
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
