/** The typed edge to `src-tauri/src/terminal/`. Keep in step with `protocol.rs`. */
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";

export interface GridSize {
  cols: number;
  rows: number;
  /** Cell size in device pixels. */
  cellWidth: number;
  cellHeight: number;
}

/** Colors as `0xRRGGBB`. */
export interface TerminalTheme {
  foreground: number;
  background: number;
  cursor: number;
  ansi: number[];
}

export interface Modifiers {
  shift: boolean;
  alt: boolean;
  right_alt?: boolean;
  ctrl: boolean;
}

export interface KeyInput {
  code: string;
  action: "press" | "repeat" | "release";
  text: string | null;
  unshifted: string | null;
  modifiers: Modifiers;
}

export interface PointerInput {
  action: "press" | "move" | "release";
  button: "none" | "left" | "middle" | "right";
  x: number;
  y: number;
  modifiers: Modifiers;
}

export type TerminalInput =
  | ({ type: "key" } & KeyInput)
  | { type: "text"; text: string }
  | ({ type: "pointer" } & PointerInput)
  | { type: "wheel"; lines: number; pointer: PointerInput }
  | { type: "scrollTo"; row: number }
  | { type: "focus"; focused: boolean }
  | { type: "resize"; size: GridSize }
  | { type: "selectAll" }
  | { type: "deselect" }
  | { type: "clear" };

export interface FindResult {
  current: number;
  total: number;
}

export type FindStep = "nearest" | "next" | "previous";

export interface TerminalLink {
  url: string;
  row: number;
  start: number;
  end: number;
}

export type TerminalEvent =
  | { type: "title"; id: number; title: string }
  | { type: "bell"; id: number }
  | { type: "exit"; id: number; failed: boolean };

export const terminalApi = {
  /** Without a project it starts in the home folder. */
  open: (project: string | null, size: GridSize, theme: TerminalTheme) =>
    invoke<number>("terminal_open", { project, size, theme }),
  /** Shows what a background task prints: `task` of the session `agent`, or of its subagent `of`. */
  follow: (agent: number, of: string | undefined, task: string, size: GridSize, theme: TerminalTheme) =>
    invoke<number>("terminal_follow", { agent, of, task, size, theme }),
  setTheme: (id: number, theme: TerminalTheme) => invoke<void>("terminal_set_theme", { id, theme }),
  list: () => invoke<{ id: number; title: string; project: string | null }[]>("terminal_list"),
  close: (id: number) => invoke<void>("terminal_close", { id }),
  /** Starts sending frames, in place of an earlier call. Returns what `detach` needs. */
  attach: (id: number, onFrame: (frame: ArrayBuffer) => void) => {
    const frames = new Channel<ArrayBuffer>(onFrame);
    return { channel: frames.id, done: invoke<void>("terminal_attach", { id, frames }) };
  },
  /** Does nothing when another view has attached in the meantime. */
  detach: (id: number, channel: number) => invoke<void>("terminal_detach", { id, frames: channel }),
  drawn: (id: number) => invoke<void>("terminal_drawn", { id }),
  input: (id: number, input: TerminalInput) => invoke<void>("terminal_input", { id, input }),
  paste: (id: number, text: string, confirmed: boolean) =>
    invoke<"pasted" | "needsConfirmation">("terminal_paste", { id, text, confirmed }),
  /** Resolves to false when nothing is selected. */
  copy: (id: number) => invoke<boolean>("terminal_copy", { id }),
  find: (id: number, query: string, step: FindStep) => invoke<FindResult>("terminal_find", { id, query, step }),
  linkAt: (id: number, x: number, y: number) => invoke<TerminalLink | null>("terminal_link_at", { id, x, y }),
  /** The newest output, as plain text. */
  text: (id: number) => invoke<string>("terminal_text", { id }),
  isBusy: (id: number) => invoke<boolean>("terminal_is_busy", { id }),
  onEvent: (handler: (event: TerminalEvent) => void): Promise<UnlistenFn> =>
    listen<TerminalEvent>("terminal", ({ payload }) => handler(payload)),
  openLink: (url: string) => openUrl(url),
};
