import { Eraser, History, type IconComponent } from "reicon-vue";

/** Runs at once, instead of becoming part of the message. */
export interface ChatAction {
  name: string;
  description: string;
  icon: IconComponent;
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
