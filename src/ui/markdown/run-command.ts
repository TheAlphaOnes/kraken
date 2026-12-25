import type { InjectionKey } from "vue";

/** Writes a command in a new terminal. The user reads it and presses Enter. */
export const RUN_COMMAND: InjectionKey<(command: string) => void> = Symbol("run command");

const SHELLS = new Set(["bash", "sh", "shell", "zsh", "console", "shellsession", "terminal"]);

/** The command in a code block. Only one line, because a second one would start the first by itself. */
export function commandOf(code: string, language?: string): string | null {
  if (!language || !SHELLS.has(language.toLowerCase())) return null;
  const command = code.trim().replace(/^\$ /, "");
  return command && !command.startsWith("#") && !/[\x00-\x1f\x7f]/.test(command) ? command : null;
}
