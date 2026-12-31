import { defineStore } from "pinia";
import { computed, shallowReactive, shallowRef } from "vue";
import { useSettingsStore } from "../../lib/settings";
import { voiceApi, type Say, type VoiceFailure } from "./api";
import { Ear, loudnessOf, tonesOf, toPcm, toWav } from "./ear";
import { openMicrophone, type Microphone } from "./microphone";

/** About one sentence. It goes when its text is written. */
export interface Turn {
  id: number;
  /** Kept until it is written, so that nothing has to be said again. */
  sound: Float32Array[];
  /** What was heard so far, before the clean-up. */
  words: string;
  /** The user has said all of it. */
  isOver: boolean;
  /** The clean text. */
  text: string | null;
  /** The live line did not write it, so it is sent as a file. */
  isMissed: boolean;
}

/** What the user says for one text field: a message box or a scratchpad. */
export interface Dictation {
  isRecording: boolean;
  /** The microphone opens. The system may ask the user first. */
  isStarting: boolean;
  /** When the recording began. */
  startedAt: number;
  hasSpoken: boolean;
  /** Not in the field yet, in the order in which they were said. */
  turns: Turn[];
  /** Why the words do not come while the user speaks, but only after each pause. */
  notLive: string | null;
  /** The turns stay, so that the user can try again. */
  problem: { message: string; needsKey: boolean } | null;
}

/** The text field. */
export interface Writer {
  /** A promise when the field is gone and the text goes to a file. */
  write: (text: string) => void | Promise<void>;
  /** Takes out what this dictation wrote. */
  discard: () => void;
}

interface Line {
  say: (say: Say) => void;
  close: () => void;
  begin: (turn: number) => void;
}

const KEY = "kraken.voice.key";

/** True while more text can come. */
export const isBusy = (one: Dictation | null) =>
  !!one && (one.isRecording || one.isStarting || (one.turns.length > 0 && !one.problem));

/** What the figure of the kraken shows. */
export const moodOf = ({ isRecording, isStarting }: Dictation) =>
  isRecording ? "hears" : isStarting ? "opens" : "writes";
export const countWords = ({ turns }: Dictation) => turns.reduce((sum, { words }) => sum + words.split(" ").length, 0);

/** From 0 to 1, as the ear hears it. */
const levelOf = (samples: Float32Array) =>
  Math.max(0, Math.min(1, (20 * Math.log10(loudnessOf(samples) + 1e-6) + 50) / 38));

/** One microphone for all fields. What was said outlives its field, so that a change of the chat loses nothing. */
export const useVoiceStore = defineStore("voice", () => {
  const settings = useSettingsStore();
  /** Only that there is one. The key itself is in the keychain, and asking there can ask the user for a password. */
  const hasKey = shallowRef(localStorage.getItem(KEY) === "yes");
  /** The user comes to the settings for the key. */
  const isSettingUp = shallowRef(false);

  const dictations = shallowReactive(new Map<string, Dictation>());
  /** Where the words go. The field tells it while it is there. */
  const writers = new Map<string, Writer>();
  /** Those that write now, one turn after the other, so that the sentences keep their order. */
  const writing = new Set<string>();
  const recording = computed(() => [...dictations].find(([, one]) => one.isRecording || one.isStarting)?.[0] ?? null);
  /** Who draws the sound. Not reactive, because it changes all the time. */
  const listeners = new Set<(bands: number[]) => void>();

  let microphone: Microphone | null = null;
  let ear = new Ear();
  let line: Line | null = null;
  let lastTurn = 0;
  /** Goes up with each start and end, so that a microphone that opens too late closes again. */
  let round = 0;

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
  const changeTurns = (id: string, which: (turn: Turn) => boolean, next: Partial<Turn>) => {
    const turns = dictations.get(id)?.turns;
    if (turns?.some(which)) change(id, { turns: turns.map((turn) => (which(turn) ? { ...turn, ...next } : turn)) });
  };

  function openLine(id: string): Line {
    /** The turns of this line, by the number that Sarvam gives them. */
    const turns: number[] = [];
    let isOver = false;
    const breaks = (reason: unknown) => {
      if (isOver) return;
      isOver = true;
      change(id, { notLive: String(reason) });
      changeTurns(id, (turn) => turns.includes(turn.id) && turn.text === null, { isMissed: true });
      void write(id);
    };
    const opened = voiceApi.open(settings.voice, (told) => {
      if (told.kind === "failed") return breaks(told.message);
      const of = ({ id }: Turn) => id === turns[told.turn];
      if (told.kind === "words") return changeTurns(id, of, { words: told.text });
      changeTurns(id, of, told.text === null ? { isMissed: true } : { text: told.text });
      void write(id);
    });
    opened.catch(breaks);
    const say = (what: Say) => {
      // In the order of the calls, also while the line opens.
      if (!isOver) opened.then((own) => voiceApi.say(own, what)).catch(breaks);
    };
    return {
      say,
      begin: (turn) => {
        turns.push(turn);
        // Else nobody would write it.
        if (isOver) changeTurns(id, (one) => one.id === turn, { isMissed: true });
        say({ kind: "begin" });
      },
      close: () => {
        isOver = true;
        void opened.then(voiceApi.close, () => {});
      },
    };
  }

  function hear(id: string, samples: Float32Array): void {
    const half = samples.length / 2;
    for (const part of listeners.size > 0 ? [samples.subarray(0, half), samples.subarray(half)] : []) {
      const level = levelOf(part);
      const bands = tonesOf(part).map((tone) => tone * level);
      for (const listener of listeners) listener(bands);
    }
    const heard = ear.push(samples);
    if (!heard) return;
    if (heard.begins) {
      const turn: Turn = { id: ++lastTurn, sound: [], words: "", isOver: false, text: null, isMissed: false };
      change(id, { hasSpoken: true, turns: [...(dictations.get(id)?.turns ?? []), turn] });
      line?.begin(turn.id);
    }
    dictations
      .get(id)
      ?.turns.find((turn) => turn.id === lastTurn)
      ?.sound.push(...heard.blocks);
    for (const block of heard.blocks) line?.say({ kind: "sound", sound: toPcm([block]) });
    if (heard.ends) endTurn(id);
  }

  function endTurn(id: string): void {
    line?.say({ kind: "end" });
    changeTurns(id, (turn) => turn.id === lastTurn, { isOver: true });
    void write(id);
  }

  async function start(id: string): Promise<void> {
    if (!hasKey.value) {
      isSettingUp.value = true;
      return;
    }
    stop();
    const own = ++round;
    dictations.set(id, {
      isRecording: false,
      isStarting: true,
      startedAt: 0,
      hasSpoken: false,
      turns: dictations.get(id)?.turns ?? [],
      notLive: null,
      problem: null,
    });
    ear = new Ear();
    // Those that failed before.
    void write(id);
    try {
      const opened = await openMicrophone(
        (samples) => own === round && microphone && hear(id, samples),
        () => own === round && stop(),
      );
      if (own !== round) return opened.close();
      microphone = opened;
      line = openLine(id);
      change(id, { isStarting: false, isRecording: true, startedAt: Date.now() });
    } catch (reason) {
      if (own !== round) return;
      change(id, { isStarting: false, problem: { message: (reason as Error).message, needsKey: false } });
    }
  }

  /** Ends the recording. What was said is still written. */
  function stop(): void {
    const id = recording.value;
    if (!id) return;
    if (ear.end()) endTurn(id);
    line?.say({ kind: "finish" });
    release(id);
    clear(id);
  }

  /** Also takes back what it wrote. */
  function cancel(id: string): void {
    if (recording.value === id) {
      line?.close();
      release(id);
    }
    writers.get(id)?.discard();
    dictations.delete(id);
  }

  function release(id: string): void {
    round++;
    microphone?.close();
    microphone = null;
    line = null;
    change(id, { isRecording: false, isStarting: false });
  }

  function clear(id: string): void {
    const one = dictations.get(id);
    if (one && !one.isRecording && !one.isStarting && one.turns.length === 0 && !one.problem) dictations.delete(id);
  }

  /** Writes all turns that are ready, from the first on. */
  async function write(id: string): Promise<void> {
    if (writing.has(id)) return;
    writing.add(id);
    try {
      for (let turn = dictations.get(id)?.turns[0]; turn; turn = dictations.get(id)?.turns[0]) {
        let { text } = turn;
        if (text === null) {
          if (!turn.isMissed || !turn.isOver) break;
          change(id, { problem: null });
          text = await voiceApi.hear(toWav(turn.sound), settings.voice);
          // Thrown away meanwhile.
          if (dictations.get(id)?.turns[0]?.id !== turn.id) continue;
        }
        const written = text ? writers.get(id)?.write(text) : undefined;
        if (written) {
          await written;
          if (dictations.get(id)?.turns[0]?.id !== turn.id) continue;
          change(id, { problem: null });
        }
        change(id, { turns: dictations.get(id)!.turns.slice(1) });
      }
    } catch (reason) {
      const { message, needsKey } = reason as VoiceFailure;
      if (needsKey) keepsKey(false);
      change(id, { problem: { message: message ?? String(reason), needsKey: !!needsKey } });
    } finally {
      writing.delete(id);
    }
    clear(id);
  }

  return {
    hasKey,
    saveKey,
    isSettingUp,
    recording,
    dictationOf: (id: string) => dictations.get(id) ?? null,
    writesTo: (id: string, writer: Writer) => void writers.set(id, writer),
    /** Tells how loud each range of tones is, from 0 to 1, 20 times a second while it records. Returns how to end that. */
    onSound(listener: (bands: number[]) => void) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    start,
    stop,
    cancel,
    retry: (id: string) => {
      change(id, { problem: null });
      void write(id);
    },
  };
});
