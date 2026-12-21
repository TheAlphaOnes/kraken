import { isMac } from "../../lib/platform";
import type { KeyInput, Modifiers } from "./api";

/** What keys type without modifiers on a US keyboard, until the real one is seen. */
const US_LAYOUT: Record<string, string> = {
  Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";",
  Quote: "'", Backquote: "`", Comma: ",", Period: ".", Slash: "/", Space: " ",
};

/** Turns browser key events into input for the terminal engine. */
export class KeyReader {
  private readonly layout = new Map<string, string>();
  private rightAlt = false;

  /** Returns null when the key belongs to an input method or types nothing yet. */
  read(event: KeyboardEvent): KeyInput | null {
    if (event.code === "AltRight") this.rightAlt = event.type === "keydown";
    if (event.code === "AltLeft" && event.type === "keydown") this.rightAlt = false;
    // 229 marks a key that an input method is handling.
    if (event.isComposing || event.keyCode === 229) return null;

    const types = event.key.length === 1 || [...event.key].length === 1;
    const plain = !event.altKey && !event.ctrlKey && !event.metaKey;
    if (types && plain && !event.shiftKey) this.layout.set(event.code, event.key);

    const actsAsAlt = event.altKey && !(isMac && this.rightAlt);
    if (event.key === "Dead" && !actsAsAlt) return null;

    const unshifted = this.unshifted(event.code);
    let text = types ? event.key : null;
    // Option changes the character on a Mac. As Alt, it must not.
    if (actsAsAlt && isMac && unshifted) {
      text = event.shiftKey ? unshifted.toUpperCase() : unshifted;
    }
    return {
      code: event.code,
      action: event.type === "keyup" ? "release" : event.repeat ? "repeat" : "press",
      text,
      unshifted,
      modifiers: { ...readModifiers(event), right_alt: this.rightAlt },
    };
  }

  private unshifted(code: string): string | null {
    const known = this.layout.get(code) ?? US_LAYOUT[code];
    if (known) return known;
    if (/^Key[A-Z]$/.test(code)) return code[3].toLowerCase();
    if (/^Digit\d$/.test(code)) return code[5];
    return null;
  }
}

export function readModifiers(event: KeyboardEvent | MouseEvent): Modifiers {
  return { shift: event.shiftKey, alt: event.altKey, ctrl: event.ctrlKey };
}
