import { isMac, shortcutLabel } from "../../lib/platform";

export const SHORTCUT_GROUPS = ["Everywhere", "Go to", "Editor", "Terminal", "Web pages"] as const;

interface Shortcut {
  group: (typeof SHORTCUT_GROUPS)[number];
  action: string;
  keys: string;
}

/** Elsewhere than on a Mac, Ctrl alone belongs to the programs in a terminal. */
const inTerminal = (key: string) => shortcutLabel(key, { shift: !isMac });
/** The terminal's own tabs add Alt on a Mac, where the views take Cmd+1 to 6. */
const terminalTab = (key: string) => (isMac ? shortcutLabel(key, { alt: true }) : inTerminal(key));

/** What people can press. The views that handle the keys own the behavior. */
export const SHORTCUTS: readonly Shortcut[] = [
  { group: "Everywhere", action: "Show or hide the left sidebar", keys: shortcutLabel("B") },
  { group: "Everywhere", action: "Show or hide the right sidebar", keys: shortcutLabel("B", { alt: true }) },
  { group: "Terminal", action: "Find or open an app of the right sidebar", keys: inTerminal("J") },
  { group: "Go to", action: "Go to Agent", keys: shortcutLabel("1") },
  { group: "Go to", action: "Go to Graph", keys: shortcutLabel("2") },
  { group: "Go to", action: "Go to Changes", keys: shortcutLabel("3") },
  { group: "Go to", action: "Go to Web", keys: shortcutLabel("4") },
  { group: "Go to", action: "Go to Terminal", keys: shortcutLabel("5") },
  { group: "Go to", action: "Go to Editor", keys: shortcutLabel("6") },
  { group: "Everywhere", action: "Open settings", keys: shortcutLabel(",") },
  { group: "Everywhere", action: "Make the app larger", keys: shortcutLabel("+") },
  { group: "Everywhere", action: "Make the app smaller", keys: shortcutLabel("-") },
  { group: "Everywhere", action: "App at its normal size", keys: shortcutLabel("0") },
  { group: "Everywhere", action: "Start speaking, or finish", keys: shortcutLabel("D", { shift: true }) },
  { group: "Editor", action: "Find a file in the project", keys: shortcutLabel("P") },
  { group: "Editor", action: "Save the open file", keys: shortcutLabel("S") },
  { group: "Editor", action: "Search in the project", keys: shortcutLabel("F", { shift: true }) },
  { group: "Editor", action: "Find in the open file", keys: shortcutLabel("F") },
  {
    group: "Editor",
    action: "Replace in the open file",
    keys: isMac ? shortcutLabel("F", { alt: true }) : shortcutLabel("H"),
  },
  { group: "Editor", action: "Go to a line", keys: isMac ? "⌃G" : "Ctrl+G" },
  { group: "Editor", action: "Wrap long lines", keys: isMac ? "⌥Z" : "Alt+Z" },
  { group: "Editor", action: "Show a Markdown file as a page or as text", keys: shortcutLabel("V", { shift: true }) },
  { group: "Editor", action: "Close the open file", keys: shortcutLabel("W") },
  { group: "Terminal", action: "New terminal", keys: inTerminal("T") },
  { group: "Terminal", action: "Close terminal", keys: inTerminal("W") },
  { group: "Terminal", action: "Go to terminal 1 to 9", keys: `${terminalTab("1")} to ${terminalTab("9")}` },
  { group: "Terminal", action: "Find in terminal output", keys: inTerminal("F") },
  { group: "Terminal", action: "Clear the terminal", keys: inTerminal("K") },
  { group: "Terminal", action: "Larger terminal text", keys: inTerminal("+") },
  { group: "Terminal", action: "Smaller terminal text", keys: inTerminal("-") },
  { group: "Web pages", action: "Address bar of the Web view", keys: shortcutLabel("L") },
  { group: "Web pages", action: "New web page", keys: shortcutLabel("T") },
  { group: "Web pages", action: "Close the web page", keys: shortcutLabel("W") },
  { group: "Web pages", action: "Reload the web page", keys: shortcutLabel("R") },
  {
    group: "Web pages",
    action: "Back or forward in the web page",
    keys: `${shortcutLabel("[")} or ${shortcutLabel("]")}`,
  },
  { group: "Terminal", action: "Open a link in the terminal", keys: isMac ? "⌘ click" : "Ctrl+click" },
];
