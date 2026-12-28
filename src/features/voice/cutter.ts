/** Cuts what is said into parts that Sarvam takes, at the pauses, so that no word is split. */

export const RATE = 16_000;
/** Of the blocks that come in, in seconds. */
const BLOCK = 0.1;
/** A part of this length ends at the next pause. */
const LONG_ENOUGH = 12;
/** Sarvam refuses more than 30. */
const LONGEST = 28;
/** So many quiet blocks are a pause between words. */
const PAUSE = 5;
/** Where the quietest place is looked for when nobody pauses. */
const LAST = 5;
/** Kept before the first word, because it can begin softly. */
const LEAD = 5;
/** Below this, nobody speaks into a microphone. */
const QUIET = 0.006;

interface Block {
  samples: Float32Array;
  loudness: number;
  isQuiet: boolean;
}

export function loudnessOf(samples: Float32Array): number {
  let sum = 0;
  for (const sample of samples) sum += sample * sample;
  return Math.sqrt(sum / (samples.length || 1));
}

export class Cutter {
  private blocks: Block[] = [];
  /** How loud the room is. It falls at once and rises slowly, so speech does not count as the room. */
  private room = 0.01;

  /** The part that ends with this block, as a WAV file. */
  push(samples: Float32Array): Uint8Array | null {
    const loudness = loudnessOf(samples);
    this.room = Math.min(loudness, this.room * 1.003 + 0.00001);
    this.blocks.push({ samples, loudness, isQuiet: loudness < Math.max(QUIET, this.room * 2.5) });
    if (this.blocks.every(({ isQuiet }) => isQuiet)) {
      this.blocks = this.blocks.slice(-LEAD);
      return null;
    }
    const seconds = this.blocks.length * BLOCK;
    if (seconds >= LONG_ENOUGH && this.blocks.slice(-PAUSE).every(({ isQuiet }) => isQuiet))
      return this.take(this.blocks.length);
    return seconds >= LONGEST ? this.take(this.quietest()) : null;
  }

  /** What is left at the end. Null when nobody spoke. */
  end(): Uint8Array | null {
    return this.blocks.some(({ isQuiet }) => !isQuiet) ? this.take(this.blocks.length) : null;
  }

  private quietest(): number {
    const from = this.blocks.length - LAST / BLOCK;
    let best = from;
    for (let i = from; i < this.blocks.length; i++) if (this.blocks[i].loudness < this.blocks[best].loudness) best = i;
    return best + 1;
  }

  private take(count: number): Uint8Array {
    return toWav(this.blocks.splice(0, count).map(({ samples }) => samples));
  }
}

/** One channel, 16 bits. */
function toWav(blocks: Float32Array[]): Uint8Array {
  const length = blocks.reduce((sum, block) => sum + block.length, 0) * 2;
  const view = new DataView(new ArrayBuffer(44 + length));
  const word = (at: number, text: string) => [...text].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
  word(0, "RIFF");
  view.setUint32(4, 36 + length, true);
  word(8, "WAVEfmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, RATE, true);
  view.setUint32(28, RATE * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  word(36, "data");
  view.setUint32(40, length, true);
  let at = 44;
  for (const block of blocks)
    for (const sample of block) {
      view.setInt16(at, Math.max(-1, Math.min(1, sample)) * 0x7fff, true);
      at += 2;
    }
  return new Uint8Array(view.buffer);
}
