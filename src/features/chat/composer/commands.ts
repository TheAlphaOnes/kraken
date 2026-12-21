import { Eraser, type IconComponent } from "reicon-vue";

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
