/** The typed edge to `src-tauri/src/voice/`. */
import { Channel, invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { VoiceSettings } from "../../lib/settings";

export interface VoiceFailure {
  message: string;
  needsKey: boolean;
}

/** What goes up the live line. A turn is about one sentence. */
export type Say = { kind: "begin" } | { kind: "sound"; sound: Uint8Array } | { kind: "end" } | { kind: "finish" };

/** What comes back. The turns of a line count from 0. */
export type Told =
  | { kind: "words"; turn: number; text: string }
  /** The clean text. Null when Sarvam failed at this turn. */
  | { kind: "written"; turn: number; text: string | null }
  | { kind: "failed"; message: string };

/** In pieces, because a call takes only so many arguments. */
function toBase64(bytes: Uint8Array): string {
  let text = "";
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(text);
}

export const voiceApi = {
  /** Asks Sarvam whether it knows the key. `null` removes it. */
  setKey: (key: string | null) => invoke<void>("voice_set_key", { key }),
  /** The live line. It can be spoken into before it is open. */
  open: (wishes: VoiceSettings, onTold: (told: Told) => void) =>
    invoke<number>("voice_open", { wishes, events: new Channel<Told>(onTold) }),
  say: (line: number, say: Say) =>
    invoke<void>("voice_say", { line, say: say.kind === "sound" ? { ...say, sound: toBase64(say.sound) } : say }),
  close: (line: number) => invoke<void>("voice_close", { line }),
  /** One sound file as text, without the live line. Rejects with a `VoiceFailure`. */
  hear: (sound: Uint8Array, wishes: VoiceSettings) => invoke<string>("voice_hear", { sound: toBase64(sound), wishes }),
  openKeyPage: () => openUrl("https://indus.sarvam.ai/key-management"),
};
