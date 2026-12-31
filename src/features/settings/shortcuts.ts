import { isMac, shortcutLabel } from "../../lib/platform";

interface Shortcut {
  action: string;
  keys: string;
}

/** Elsewhere than on a Mac, Ctrl alone belongs to the programs in a terminal. */
const inTerminal = (key: string) => shortcutLabel(key, { shift: !isMac });
/** The terminal's own tabs add Alt on a Mac, where the views take Cmd+1 to 6. */
const terminalTab = (key: string) => (isMac ? shortcutLabel(key, { alt: true }) : inTerminal(key));

/** What people can press. The views that handle the keys own the behavior. */
export const SHORTCUTS: readonly Shortcut[] = [
  { action: "Show or hide the left sidebar", keys: shortcutLabel("B") },
  { action: "Show or hide the right sidebar", keys: shortcutLabel("B", { alt: true }) },
  { action: "Find or open an app of the right sidebar", keys: inTerminal("J") },
  { action: "Go to Agent", keys: shortcutLabel("1") },
  { action: "Go to Graph", keys: shortcutLabel("2") },
  { action: "Go to Changes", keys: shortcutLabel("3") },
  { action: "Go to Web", keys: shortcutLabel("4") },
  { action: "Go to Terminal", keys: shortcutLabel("5") },
  { action: "Go to Editor", keys: shortcutLabel("6") },
  { action: "Open settings", keys: shortcutLabel(",") },
  { action: "Make the app larger", keys: shortcutLabel("+") },
  { action: "Make the app smaller", keys: shortcutLabel("-") },
  { action: "App at its normal size", keys: shortcutLabel("0") },
  { action: "Start speaking, or finish", keys: shortcutLabel("D", { shift: true }) },
  { action: "Find a file in the project", keys: shortcutLabel("P") },
  { action: "Save the open file", keys: shortcutLabel("S") },
  { action: "Search in the project", keys: shortcutLabel("F", { shift: true }) },
  { action: "Find in the open file", keys: shortcutLabel("F") },
  { action: "Replace in the open file", keys: isMac ? shortcutLabel("F", { alt: true }) : shortcutLabel("H") },
  { action: "Go to a line", keys: isMac ? "⌃G" : "Ctrl+G" },
  { action: "Wrap long lines", keys: isMac ? "⌥Z" : "Alt+Z" },
  { action: "Show a Markdown file as a page or as text", keys: shortcutLabel("V", { shift: true }) },
  { action: "Close the open file", keys: shortcutLabel("W") },
  { action: "New terminal", keys: inTerminal("T") },
  { action: "Close terminal", keys: inTerminal("W") },
  { action: "Go to terminal 1 to 9", keys: `${terminalTab("1")} to ${terminalTab("9")}` },
  { action: "Find in terminal output", keys: inTerminal("F") },
  { action: "Clear the terminal", keys: inTerminal("K") },
  { action: "Larger terminal text", keys: inTerminal("+") },
  { action: "Smaller terminal text", keys: inTerminal("-") },
  { action: "Address bar of the Web view", keys: shortcutLabel("L") },
  { action: "New web page", keys: shortcutLabel("T") },
  { action: "Close the web page", keys: shortcutLabel("W") },
  { action: "Reload the web page", keys: shortcutLabel("R") },
  { action: "Back or forward in the web page", keys: `${shortcutLabel("[")} or ${shortcutLabel("]")}` },
  { action: "Open a link in the terminal", keys: isMac ? "⌘ click" : "Ctrl+click" },
];
