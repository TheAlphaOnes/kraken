export const isMac = navigator.userAgent.includes("Mac");
export const isWindows = navigator.userAgent.includes("Windows");

/** Whether the main shortcut key is down: Command on a Mac, Ctrl elsewhere. */
export function hasMainModifier(event: KeyboardEvent | MouseEvent): boolean {
  return isMac ? event.metaKey : event.ctrlKey;
}

/** Writes a shortcut the way the system shows it, such as "⌘B" or "Ctrl+B". */
export function shortcutLabel(key: string, { shift = false, alt = false } = {}): string {
  if (isMac) return `${alt ? "⌥" : ""}${shift ? "⇧" : ""}⌘${key}`;
  return ["Ctrl", alt && "Alt", shift && "Shift", key].filter(Boolean).join("+");
}
