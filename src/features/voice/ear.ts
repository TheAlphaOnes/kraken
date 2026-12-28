/** Finds where the user begins and ends to speak. About one sentence is a turn. */

export const RATE = 16_000;
/** Of the blocks that come in, in seconds. */
const BLOCK = 0.1;
/** So many quiet blocks end a turn. Shorter ones are breaths, and the clean-up needs the whole sentence. */
const PAUSE = 8;
/** After this, in seconds, a breath is enough. */
const LONG = 14;
const BREATH = 3;
/** Sarvam refuses more than 30 when a turn has to be sent again. */
const LONGEST = 28;
/** Kept before the first word, because it can begin softly. */
const LEAD = 4;
/** Below this, nobody speaks into a microphone. */
const QUIET = 0.006;

export interface Heard {
  begins: boolean;
  /** With those from just before the first word. */
  blocks: Float32Array[];
  ends: boolean;
}

export function loudnessOf(samples: Float32Array): number {
  let sum = 0;
  for (const sample of samples) sum += sample * sample;
  return Math.sqrt(sum / (samples.length || 1));
}

/** Ranges of a voice in hertz, from its hum to its hiss, each at a few places. */
const TONES = [
  [120, 170, 230, 300],
  [400, 520, 680, 850],
  [1100, 1400, 1800, 2200],
  [2800, 3500, 4500, 5800],
];
/** High tones are always softer, so they count more. */
const WEIGHTS = [1, 1.3, 3, 6];

/** How strong each range is beside the others, from 0 to 1. The Goertzel algorithm, because so few tones need no library. */
export function tonesOf(samples: Float32Array): number[] {
  const strengths = TONES.map((range, i) => {
    let sum = 0;
    for (const tone of range) {
      const turn = 2 * Math.cos((2 * Math.PI * tone) / RATE);
      let [before, last] = [0, 0];
      for (const sample of samples) [before, last] = [last, sample + turn * last - before];
      sum += last * last + before * before - turn * last * before;
    }
    return Math.sqrt(Math.max(0, sum)) * WEIGHTS[i];
  });
  const most = Math.max(...strengths) || 1;
  return strengths.map((strength) => Math.sqrt(strength / most));
}

export class Ear {
  private before: Float32Array[] = [];
  /** How loud the room is. It falls at once and rises slowly, so speech does not count as the room. */
  private room = 0.01;
  /** Blocks of the turn. 0 while nobody speaks. */
  private length = 0;
  private quiet = 0;

  /** Null while nobody speaks. */
  push(samples: Float32Array): Heard | null {
    const loudness = loudnessOf(samples);
    this.room = Math.min(loudness, this.room * 1.003 + 0.00001);
    const isQuiet = loudness < Math.max(QUIET, this.room * 2.5);
    const begins = this.length === 0;
    if (begins) {
      this.before = [...this.before.slice(-LEAD), samples];
      if (isQuiet) return null;
    }
    const blocks = begins ? this.before : [samples];
    this.length += blocks.length;
    this.quiet = isQuiet ? this.quiet + 1 : 0;
    const seconds = this.length * BLOCK;
    const ends = this.quiet >= (seconds >= LONG ? BREATH : PAUSE) || seconds >= LONGEST;
    if (ends) this.end();
    return { begins, blocks, ends };
  }

  /** Whether the user was still speaking. */
  end(): boolean {
    const wasSpeaking = this.length > 0;
    this.before = [];
    this.length = this.quiet = 0;
    return wasSpeaking;
  }
}

/** 16 bits, as Sarvam wants them. */
export function toPcm(blocks: Float32Array[], start = 0): Uint8Array {
  const view = new DataView(new ArrayBuffer(start + blocks.reduce((sum, block) => sum + block.length, 0) * 2));
  let at = start;
  for (const block of blocks)
    for (const sample of block) {
      view.setInt16(at, Math.max(-1, Math.min(1, sample)) * 0x7fff, true);
      at += 2;
    }
  return new Uint8Array(view.buffer);
}

/** A file with one channel. */
export function toWav(blocks: Float32Array[]): Uint8Array {
  const bytes = toPcm(blocks, 44);
  const view = new DataView(bytes.buffer);
  const word = (at: number, text: string) => [...text].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
  word(0, "RIFF");
  view.setUint32(4, bytes.length - 8, true);
  word(8, "WAVEfmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, RATE, true);
  view.setUint32(28, RATE * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  word(36, "data");
  view.setUint32(40, bytes.length - 44, true);
  return bytes;
}
