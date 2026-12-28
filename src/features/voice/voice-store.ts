import { defineStore } from "pinia";
import { computed, shallowReactive, shallowRef } from "vue";
import { useSettingsStore } from "../../lib/settings";
import { voiceApi, type VoiceFailure } from "./api";
import { Cutter, loudnessOf } from "./cutter";
import { openMicrophone, type Microphone } from "./microphone";

/** What the user says for one message box. */
export interface Dictation {
  isRecording: boolean;
  /** The microphone opens. The system may ask the user first. */
  isStarting: boolean;
  /** When the recording began. */
  startedAt: number;
  /** From 0 to 1, of the last moment. */
  level: number;
  /** Recorded and not written yet, in the order in which it was said. */
  parts: Uint8Array[];
  isWriting: boolean;
  /** The parts stay, so that the user can try again. */
  problem: { message: string; needsKey: boolean } | null;
}

const KEY = "kraken.voice.key";

/** One microphone for all message boxes. What was said outlives its box, so that a change of the chat loses nothing. */
export const useVoiceStore = defineStore("voice", () => {
  const settings = useSettingsStore();
  /** Only that there is one. The key itself is in the keychain, and asking there can ask the user for a password. */
  const hasKey = shallowRef(localStorage.getItem(KEY) === "yes");
  /** The user comes to the settings for the key. */
  const isSettingUp = shallowRef(false);

  const dictations = shallowReactive(new Map<string, Dictation>());
  /** Where the words go. The message box tells it while it is there. */
  const writers = new Map<string, (text: string) => void>();
  const recording = computed(() => [...dictations].find(([, one]) => one.isRecording || one.isStarting)?.[0] ?? null);

  let microphone: Microphone | null = null;
  let cutter = new Cutter();
  /** Goes up with each start and end, so that a microphone that opens too late closes again. */
  let turn = 0;

  function keepsKey(has: boolean): void {
    hasKey.value = has;
    if (has) localStorage.setItem(KEY, "yes");
    else localStorage.removeItem(KEY);
  }

  async function saveKey(key: string | null): Promise<void> {
    await voiceApi.setKey(key);
    keepsKey(key !== null);
  }

  const change = (id: string, next: Partial<Dictation>) => {
    const before = dictations.get(id);
    if (before) dictations.set(id, { ...before, ...next });
  };

  async function start(id: string): Promise<void> {
    if (!hasKey.value) {
      isSettingUp.value = true;
      return;
    }
    stop();
    const own = ++turn;
    const waiting = dictations.get(id)?.parts ?? [];
    dictations.set(id, {
      isRecording: false,
      isStarting: true,
      startedAt: 0,
      level: 0,
      parts: waiting,
      isWriting: dictations.get(id)?.isWriting ?? false,
      problem: null,
    });
    cutter = new Cutter();
    // Those that failed before.
    if (waiting.length > 0) void write(id);
    try {
      const opened = await openMicrophone(
        (samples) => {
          if (own !== turn) return;
          // The ear hears loudness as the root of the root.
          change(id, { level: Math.min(1, Math.sqrt(loudnessOf(samples)) * 1.6) });
          add(id, cutter.push(samples));
        },
        () => own === turn && stop(),
      );
      if (own !== turn) return opened.close();
      microphone = opened;
      change(id, { isStarting: false, isRecording: true, startedAt: Date.now() });
    } catch (reason) {
      if (own !== turn) return;
      change(id, { isStarting: false, problem: { message: (reason as Error).message, needsKey: false } });
    }
  }

  /** Ends the recording. What was said is still written. */
  function stop(): void {
    const id = recording.value;
    if (!id) return;
    const rest = cutter.end();
    release(id);
    add(id, rest);
    clear(id);
  }

  /** Also throws away what is not written yet. */
  function cancel(id: string): void {
    if (recording.value === id) release(id);
    dictations.delete(id);
  }

  function release(id: string): void {
    turn++;
    microphone?.close();
    microphone = null;
    change(id, { isRecording: false, isStarting: false, level: 0 });
  }

  function clear(id: string): void {
    const one = dictations.get(id);
    if (one && !one.isRecording && !one.isStarting && one.parts.length === 0 && !one.problem) dictations.delete(id);
  }

  function add(id: string, part: Uint8Array | null): void {
    const one = dictations.get(id);
    if (!part || !one) return;
    change(id, { parts: [...one.parts, part] });
    void write(id);
  }

  /** One part after the other, so that the words keep their order. */
  async function write(id: string): Promise<void> {
    if (dictations.get(id)?.isWriting) return;
    change(id, { isWriting: true, problem: null });
    for (let part = dictations.get(id)?.parts[0]; part; part = dictations.get(id)?.parts[0]) {
      try {
        const text = await voiceApi.hear(part, settings.voice);
        // Cancelled meanwhile.
        if (dictations.get(id)?.parts[0] !== part) return;
        if (text) writers.get(id)?.(text);
        change(id, { parts: dictations.get(id)!.parts.slice(1) });
      } catch (reason) {
        if (dictations.get(id)?.parts[0] !== part) return;
        const { message, needsKey } = reason as VoiceFailure;
        if (needsKey) keepsKey(false);
        change(id, { isWriting: false, problem: { message: message ?? String(reason), needsKey: !!needsKey } });
        return;
      }
    }
    change(id, { isWriting: false });
    clear(id);
  }

  return {
    hasKey,
    saveKey,
    isSettingUp,
    recording,
    dictationOf: (id: string) => dictations.get(id) ?? null,
    writesTo: (id: string, writer: (text: string) => void) => void writers.set(id, writer),
    start,
    stop,
    cancel,
    retry: (id: string) => void write(id),
  };
});
