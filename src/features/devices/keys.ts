/** Keys of the keyboard as USB HID usages, which the simulator takes as its hardware keyboard. */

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

/** The keys that an agent can name. */
export const NAMED_KEYS: Record<string, number> = {
  return: USAGES.Enter,
  delete: USAGES.Backspace,
  tab: USAGES.Tab,
  escape: USAGES.Escape,
  up: USAGES.ArrowUp,
  down: USAGES.ArrowDown,
  left: USAGES.ArrowLeft,
  right: USAGES.ArrowRight,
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
