/**
 * Keys of the keyboard as USB HID usages, which the simulator takes as its hardware keyboard, and as Android
 * keycodes, which an emulator takes. Keep the two in step.
 */

/** The `code` of a key on a US keyboard. */
const USAGES: Record<string, number> = {
  KeyA: 4,
  KeyB: 5,
  KeyC: 6,
  KeyD: 7,
  KeyE: 8,
  KeyF: 9,
  KeyG: 10,
  KeyH: 11,
  KeyI: 12,
  KeyJ: 13,
  KeyK: 14,
  KeyL: 15,
  KeyM: 16,
  KeyN: 17,
  KeyO: 18,
  KeyP: 19,
  KeyQ: 20,
  KeyR: 21,
  KeyS: 22,
  KeyT: 23,
  KeyU: 24,
  KeyV: 25,
  KeyW: 26,
  KeyX: 27,
  KeyY: 28,
  KeyZ: 29,
  Digit1: 30,
  Digit2: 31,
  Digit3: 32,
  Digit4: 33,
  Digit5: 34,
  Digit6: 35,
  Digit7: 36,
  Digit8: 37,
  Digit9: 38,
  Digit0: 39,
  Enter: 40,
  Escape: 41,
  Backspace: 42,
  Tab: 43,
  Space: 44,
  Minus: 45,
  Equal: 46,
  BracketLeft: 47,
  BracketRight: 48,
  Backslash: 49,
  Semicolon: 51,
  Quote: 52,
  Backquote: 53,
  Comma: 54,
  Period: 55,
  Slash: 56,
  CapsLock: 57,
  F1: 58,
  F2: 59,
  F3: 60,
  F4: 61,
  F5: 62,
  F6: 63,
  F7: 64,
  F8: 65,
  F9: 66,
  F10: 67,
  F11: 68,
  F12: 69,
  Insert: 73,
  Home: 74,
  PageUp: 75,
  Delete: 76,
  End: 77,
  PageDown: 78,
  ArrowRight: 79,
  ArrowLeft: 80,
  ArrowDown: 81,
  ArrowUp: 82,
  NumpadDivide: 84,
  NumpadMultiply: 85,
  NumpadSubtract: 86,
  NumpadAdd: 87,
  NumpadEnter: 88,
  Numpad1: 89,
  Numpad2: 90,
  Numpad3: 91,
  Numpad4: 92,
  Numpad5: 93,
  Numpad6: 94,
  Numpad7: 95,
  Numpad8: 96,
  Numpad9: 97,
  Numpad0: 98,
  NumpadDecimal: 99,
  ControlLeft: 224,
  ShiftLeft: 225,
  AltLeft: 226,
  MetaLeft: 227,
  ControlRight: 228,
  ShiftRight: 229,
  AltRight: 230,
  MetaRight: 231,
};

export const usageOf = (code: string): number | undefined => USAGES[code];

/** The same keys as `KeyEvent` of Android numbers them. Without the Command keys: alone they open a launcher. */
const KEYCODES: Record<string, number> = {
  ...Object.fromEntries([..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].map((letter, q) => [`Key${letter}`, 29 + q])),
  ...Object.fromEntries([..."0123456789"].map((digit, q) => [`Digit${digit}`, 7 + q])),
  ...Object.fromEntries([..."0123456789"].map((digit, q) => [`Numpad${digit}`, 144 + q])),
  ...Object.fromEntries(Array.from({ length: 12 }, (_, q) => [`F${q + 1}`, 131 + q])),
  Enter: 66,
  Escape: 111,
  Backspace: 67,
  Tab: 61,
  Space: 62,
  Minus: 69,
  Equal: 70,
  BracketLeft: 71,
  BracketRight: 72,
  Backslash: 73,
  Semicolon: 74,
  Quote: 75,
  Backquote: 68,
  Comma: 55,
  Period: 56,
  Slash: 76,
  CapsLock: 115,
  Insert: 124,
  Home: 122,
  PageUp: 92,
  Delete: 112,
  End: 123,
  PageDown: 93,
  ArrowRight: 22,
  ArrowLeft: 21,
  ArrowDown: 20,
  ArrowUp: 19,
  NumpadDivide: 154,
  NumpadMultiply: 155,
  NumpadSubtract: 156,
  NumpadAdd: 157,
  NumpadEnter: 160,
  NumpadDecimal: 158,
  ControlLeft: 113,
  ShiftLeft: 59,
  AltLeft: 57,
  ControlRight: 114,
  ShiftRight: 60,
  AltRight: 58,
};

export const keycodeOf = (code: string): number | undefined => KEYCODES[code];

/** The keys that are held, as Android's `metaState`. */
export function metaOf(held: { shiftKey: boolean; altKey: boolean; ctrlKey: boolean; metaKey: boolean }): number {
  return (
    (held.shiftKey ? 0x41 : 0) | (held.altKey ? 0x12 : 0) | (held.ctrlKey ? 0x3000 : 0) | (held.metaKey ? 0x30000 : 0)
  );
}

/** An emulator types a whole text itself, as long as it is ASCII. */
export const isAndroidChar = (char: string) => /^[\x20-\x7e\n\t]$/.test(char);

/** The keys that an agent can name, by their `code`. */
export const NAMED_KEYS: Record<string, string> = {
  return: "Enter",
  delete: "Backspace",
  tab: "Tab",
  escape: "Escape",
  up: "ArrowUp",
  down: "ArrowDown",
  left: "ArrowLeft",
  right: "ArrowRight",
};

export interface CharKey {
  usage: number;
  shift: boolean;
}

/** What a character needs on a US keyboard, for typing text into a simulator. */
const CHARS: Record<string, CharKey> = (() => {
  const map: Record<string, CharKey> = {};
  for (let q = 0; q < 26; q++) {
    const usage = 4 + q;
    map[String.fromCharCode(97 + q)] = { usage, shift: false };
    map[String.fromCharCode(65 + q)] = { usage, shift: true };
  }
  const digits = "1234567890";
  const shiftedDigits = "!@#$%^&*()";
  for (let q = 0; q < 10; q++) {
    map[digits[q]] = { usage: 30 + q, shift: false };
    map[shiftedDigits[q]] = { usage: 30 + q, shift: true };
  }
  const pairs: [string, string, number][] = [
    ["-", "_", 45],
    ["=", "+", 46],
    ["[", "{", 47],
    ["]", "}", 48],
    ["\\", "|", 49],
    [";", ":", 51],
    ["'", '"', 52],
    ["`", "~", 53],
    [",", "<", 54],
    [".", ">", 55],
    ["/", "?", 56],
  ];
  for (const [plain, shifted, usage] of pairs) {
    map[plain] = { usage, shift: false };
    map[shifted] = { usage, shift: true };
  }
  map[" "] = { usage: 44, shift: false };
  map["\n"] = { usage: 40, shift: false };
  map["\t"] = { usage: 43, shift: false };
  return map;
})();

export const charKey = (char: string): CharKey | undefined => CHARS[char];
