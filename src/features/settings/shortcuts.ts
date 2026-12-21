import { isMac, shortcutLabel } from "../../lib/platform";

interface Shortcut {
  action: string;
  keys: string;
}

/** Elsewhere than on a Mac, Ctrl alone belongs to the programs in a terminal. */
const inTerminal = (key: string) => shortcutLabel(key, { shift: !isMac });

/** What people can press. The views that handle the keys own the behavior. */
export const SHORTCUTS: readonly Shortcut[] = [
  { action: "Show or hide the left sidebar", keys: shortcutLabel("B") },
  { action: "Show or hide the right sidebar", keys: shortcutLabel("B", { alt: true }) },
  { action: "Open settings", keys: shortcutLabel(",") },
  { action: "Find a file in the project", keys: shortcutLabel("P") },
  { action: "Save the open file", keys: shortcutLabel("S") },
  { action: "Find and replace in the open file", keys: shortcutLabel("F") },
  { action: "Close the open file", keys: shortcutLabel("W") },
  { action: "New terminal", keys: inTerminal("T") },
  { action: "Close terminal", keys: inTerminal("W") },
  { action: "Go to terminal 1 to 9", keys: `${inTerminal("1")} to ${inTerminal("9")}` },
  { action: "Find in terminal output", keys: inTerminal("F") },
  { action: "Clear the terminal", keys: inTerminal("K") },
  { action: "Larger terminal text", keys: inTerminal("+") },
  { action: "Smaller terminal text", keys: inTerminal("-") },
  { action: "Open a link in the terminal", keys: isMac ? "⌘ click" : "Ctrl+click" },
];
