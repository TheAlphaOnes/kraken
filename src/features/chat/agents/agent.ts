import type { AgentEvent, Message } from "../conversation";

/** What the chat needs from anything that can answer. */

export interface Model {
  id: string;
  name: string;
  /** Tells models with the same name apart, such as the provider. */
  detail?: string;
  /** Answers when the user chose none. */
  isDefault: boolean;
  /** From low to high. Empty when there is no choice. */
  efforts: string[];
  /** Missing when the agent does not tell. */
  defaultEffort?: string;
}

/** Instructions that the user installed for the agent. */
export interface Skill {
  id: string;
  description: string;
  /** Where its instructions are, for a skill of the project that the agent does not know by itself. */
  path?: string;
}

/** How much the agent may do without asking, in its own words. */
export interface Mode {
  id: string;
  name: string;
  description: string;
  isDefault: boolean;
  /** Nothing is asked and nothing is protected. */
  isRisky: boolean;
}

/** A command that the agent knows by itself, such as `/compact`. */
export interface Command {
  /** Without the slash. */
  id: string;
  description: string;
}

/** What the user can start by name. */
export interface Offer {
  skills: Skill[];
  commands: Command[];
}

export type AgentState =
  { type: "ready" } | { type: "missing"; installUrl: string } | { type: "signedOut"; command: string };

export interface ReplyOptions {
  /** The id of a model. Null is the agent's own default. */
  model: string | null;
  /** Null is the model's own default. */
  effort: string | null;
  /** The id of a mode. Null is the agent's default. */
  mode: string | null;
  signal: AbortSignal;
}

/** Answers the last message. After an abort it ends as soon as it can. */
export type Answer = (messages: readonly Message[], options: ReplyOptions) => AsyncIterable<AgentEvent>;

/** One chat with an agent. It may remember what was said before. */
export interface Connection {
  answer: Answer;
  close: () => void;
}

/** `project` is the path of the folder to work in. */
export interface Agent {
  id: string;
  name: string;
  state: (project: string) => Promise<AgentState>;
  models: (project: string) => Promise<Model[]>;
  modes: (project: string) => Promise<Mode[]>;
  offer: (project: string) => Promise<Offer>;
  connect: (project: string) => Connection;
}
