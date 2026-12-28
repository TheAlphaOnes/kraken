/** The typed edge to `src-tauri/src/voice.rs`. */
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { VoiceSettings } from "../../lib/settings";

export interface VoiceFailure {
  message: string;
  needsKey: boolean;
}

/** In pieces, because a call takes only so many arguments. */
function toBase64(bytes: Uint8Array): string {
  let text = "";
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(text);
}

export const voiceApi = {
  /** Asks Sarvam whether it knows the key. `null` removes it. */
  setKey: (key: string | null) => invoke<void>("voice_set_key", { key }),
  /** What was said, as text. Rejects with a `VoiceFailure`. */
  hear: (sound: Uint8Array, wishes: VoiceSettings) => invoke<string>("voice_hear", { sound: toBase64(sound), wishes }),
  openKeyPage: () => openUrl("https://indus.sarvam.ai/key-management"),
};
