import type { TerminalTheme } from "./api";

const ANSI = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];

/** Reads the terminal colors from the design tokens. */
export function readTerminalTheme(): TerminalTheme {
  return {
    foreground: readColor("--text-primary"),
    background: readColor("--bg-panel"),
    cursor: readColor("--terminal-cursor"),
    ansi: [
      ...ANSI.map((name) => readColor(`--terminal-${name}`)),
      ...ANSI.map((name) => readColor(`--terminal-bright-${name}`)),
    ],
  };
}

/** A `#rrggbb` token as `0xRRGGBB`. */
export function readColor(token: string): number {
  const value = getComputedStyle(document.documentElement).getPropertyValue(token).trim();
  if (!/^#[0-9a-f]{6}$/i.test(value)) throw new Error(`The token ${token} must be a #rrggbb color.`);
  return Number.parseInt(value.slice(1), 16);
}
