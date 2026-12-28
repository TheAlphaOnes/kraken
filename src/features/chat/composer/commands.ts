import {
  ChatRoundLine,
  Clock,
  Cpu,
  Edit,
  Eraser,
  Flash,
  History,
  ShieldCheck,
  Users,
  X,
  type IconComponent,
} from "reicon-vue";

/** Runs at once, instead of becoming part of the message. */
export interface ChatAction {
  name: string;
  description: string;
  icon: IconComponent;
  /** Leaves the chat for another view. These come last. */
  leaves?: boolean;
  run: () => void;
}

export const CLEAR_COMMAND = {
  name: "clear",
  description: "Start a new chat",
  icon: Eraser,
} satisfies Omit<ChatAction, "run">;

export const RESUME_COMMAND = {
  name: "resume",
  description: "Go on with an earlier session of an agent",
  icon: History,
} satisfies Omit<ChatAction, "run">;

export const RENAME_COMMAND = {
  name: "rename",
  description: "Name this chat after what it is about",
  icon: Edit,
} satisfies Omit<ChatAction, "run">;

export const BY_THE_WAY_COMMAND = {
  name: "btw",
  description: "Ask on the side. It knows this chat, and does not disturb it",
  icon: ChatRoundLine,
} satisfies Omit<ChatAction, "run">;

export const SUBAGENTS_COMMAND = {
  name: "subagents",
  description: "See, stop and clear the subagents of this chat",
  icon: Users,
} satisfies Omit<ChatAction, "run">;

export const CLEAR_SUBAGENTS_COMMAND = {
  name: "clear-subagents",
  description: "Clear the finished subagents from the sidebar",
  icon: X,
} satisfies Omit<ChatAction, "run">;

export const AUTO_CONTINUE_COMMAND = {
  name: "auto-continue",
  description: "Go on by itself when the limit starts again",
  icon: Clock,
} satisfies Omit<ChatAction, "run">;

export const WHEN_IDLE_COMMAND = {
  name: "when-idle",
  description: "Let the agent decide what to do when the chat is idle",
  icon: Clock,
} satisfies Omit<ChatAction, "run">;

/** Every agent has these in its terminal. Here they open the pickers of the message box. */
export const PICKER_COMMANDS = {
  model: { name: "model", description: "Choose the agent and its model", icon: Cpu },
  effort: { name: "effort", description: "Choose how much the model thinks", icon: Flash },
  permissions: { name: "permissions", description: "Choose what the agent may do without asking", icon: ShieldCheck },
} satisfies Record<string, Omit<ChatAction, "run">>;
