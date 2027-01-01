import type { GridSize, TerminalTheme } from "../../terminal/api";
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

/** A way to sign in that the agent handles by itself, often in the browser. */
export interface SignIn {
  id: string;
  name: string;
}

/** Whether an agent can work, and what the user can choose for it. */
export type AgentListing =
  | { type: "ready"; models: Model[]; modes: Mode[] }
  | { type: "missing"; installUrl: string | null; installCommand: string | null }
  /** The command is for a terminal. */
  | { type: "signedOut"; command: string | null; methods: SignIn[] };

export interface ReplyOptions {
  /** The id of a model. Null is the agent's own default. */
  model: string | null;
  /** Null is the model's own default. */
  effort: string | null;
  /** The id of a mode. Null is the agent's default. */
  mode: string | null;
  /** The mode asks nothing. */
  isRisky: boolean;
  /** The ids of the agents that may work for this one, in a session that starts now. */
  others: string[];
  /** What only the agent reads, after the message. */
  note?: string;
  /** It only answers a question, so it plans nothing in the drawing. */
  isAside?: boolean;
  signal: AbortSignal;
}

/** What the agent already did in a folder, also outside KrakenCode. */
export interface PastSession {
  id: string;
  title: string;
  /** In milliseconds. */
  updatedAt: number;
}

/** What was said in one, in order. */
export type Said = { by: "user"; text: string } | { by: "agent"; event: AgentEvent };

/** Answers the last message. After an abort it ends as soon as it can, and its subagents go on. */
export type Answer = (messages: readonly Message[], options: ReplyOptions) => AsyncIterable<AgentEvent>;

/** What an agent left running, such as a server. */
export interface BackgroundTask {
  /** Unique among those of the same source. */
  id: string;
  /** The session and the subagent that it belongs to. */
  source: string;
  /** The command. */
  title: string;
  /** The id of the subagent that started it. */
  subagent?: string;
  /** Both in milliseconds. */
  startedAt: number;
  endedAt?: number;
  /** Of a server. */
  port?: number;
  hasOutput: boolean;
  status: "running" | "stopping" | "ended" | "failed" | "stopped";
  stop: () => Promise<void>;
  /** The last lines that it printed. */
  output: () => Promise<string>;
  /** Opens a terminal that shows what it prints, and returns the id of that. */
  follow: (size: GridSize, theme: TerminalTheme) => Promise<number>;
}

/** A subagent of another agent that is done. The agent of the chat can give it more work. */
export interface RetiredSubagent {
  id: string;
  /** The id of its agent. */
  agent: string;
  session: string;
  title: string;
  model?: string;
  effort?: string;
  /** It failed or was stopped. */
  failed: boolean;
}

/** What comes from an agent also between two replies. */
export interface AppReply {
  text: string;
  /** Pictures for the agent to look at, as base64. */
  pictures?: { mediaType: string; data: string }[];
}

export interface Listener {
  /** Those of the chat, asked for when the agent starts. */
  retired: () => RetiredSubagent[];
  /** All tasks of one source, in place of those before. */
  tasks: (source: string, tasks: BackgroundTask[]) => void;
  /** The browser of the chat is open. Its picture comes from this port. */
  browser: (port: number) => void;
  /** The agent uses a tool of the app. Resolves to what it hears, and rejects with why not. */
  useApp: (tool: string, input: Record<string, unknown>) => Promise<string | AppReply>;
  /** The agent works by itself. `goOn` has its reply. */
  woke: () => void;
  /** What a subagent does or asks after the end of its reply. */
  later: (event: AgentEvent) => void;
  /** The agent has ended, and its subagents with it. */
  gone: () => void;
  /** Something that the user did between two replies had no effect. */
  problem: (message: string) => void;
}

/** What the user gives to another agent, or to one more of the same kind. */
export interface Assignment {
  /** The id of the agent that does it. */
  agent: string;
  title: string;
  /** The id of a session to go on with. */
  earlier?: string;
  model: string | null;
  effort: string | null;
  /** Those of the chat. */
  mode: string | null;
  isRisky: boolean;
  others: string[];
}

/** One chat with an agent. It may remember what was said before. */
export interface Connection {
  answer: Answer;
  /** Sends the last message into the reply that is being written. False when the agent has to stop for that. */
  steer: (messages: readonly Message[]) => Promise<boolean>;
  /** Asks for a message that the agent did not read yet, by how many came after it. */
  takeBack: (later: number) => Promise<boolean>;
  /** Gives the last message to a subagent, also between two replies. Rejects when that cannot start. */
  assign: (messages: readonly Message[], assignment: Assignment) => Promise<void>;
  /** Gives the last message to a subagent of another agent that works. False when it does not work now. */
  writeToSubagent: (messages: readonly Message[], subagent: string, shown: string) => Promise<boolean>;
  /** The reply that the agent began by itself. */
  goOn: (signal: AbortSignal) => AsyncIterable<AgentEvent>;
  /** Such a reply waits to be read. */
  isAwake: () => boolean;
  /** The number of its program in Rust, while it runs. */
  session: () => number | null;
  /** Rejects when the agent cannot stop one alone. */
  stopSubagent: (id: string) => Promise<void>;
  close: () => void;
}

/** `project` is the path of the folder to work in. */
export interface Agent {
  id: string;
  name: string;
  /** The id of the agent, when this is another account of the user for it. */
  accountOf?: string;
  /** It can read a message in the middle of its reply. */
  canSteer: boolean;
  /** It can give such a message back until it has read it. */
  canTakeBack: boolean;
  /** What an agent runs that the user added. Missing for those of the app. */
  command?: string;
  /** An SVG in one color. Missing for those of the app, which have their own logos. */
  icon?: string;
  listing: (project: string) => Promise<AgentListing>;
  /** Waits for the user. `method` is the id of a way to sign in. */
  signIn: (project: string, method: string) => Promise<void>;
  offer: (project: string) => Promise<Offer>;
  pastSessions: (project: string) => Promise<PastSession[]>;
  recall: (project: string, session: string) => Promise<Said[]>;
  /**
   * `worktree` is where it works, when that is not the folder of the project. `earlier` is the id of a session to go
   * on with. With `isCopy`, that one stays as it is.
   */
  connect: (project: string, listener: Listener, worktree?: string, earlier?: string, isCopy?: boolean) => Connection;
}
