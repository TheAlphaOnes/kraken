/** The kraken that hears the user, as a field of dots. It only knows numbers, `VoiceKraken.vue` draws them. */

export const ROWS = 20;
/** One for each tentacle of a side, from low to high tones. */
export const BANDS = 4;

export type Mood = "opens" | "hears" | "writes";

export interface Scene {
  /** In seconds. Stands still without animations. */
  time: number;
  mood: Mood;
  /** How loud each tone is, from 0 to 1. */
  bands: number[];
  /** In dots. */
  pointer: { x: number; y: number } | null;
}

interface Bubble {
  x: number;
  y: number;
  speed: number;
  size: number;
  phase: number;
}

/** How far each tentacle reaches, how it waves, and where it ends. */
const TENTACLES = [
  { reach: 0.62, waves: 1.3, speed: 2.1, phase: 0.4, end: 0.86 },
  { reach: 1, waves: 2.4, speed: 2.7, phase: 2.2, end: 0.58 },
  { reach: 0.82, waves: 2, speed: 3.3, phase: 4.1, end: 0.3 },
  { reach: 0.42, waves: 1.2, speed: 3.9, phase: 5.3, end: 0.14 },
] as const;
const HEAD = { width: 9.5, height: 7 };
/** The last part of a tentacle rolls up. */
const CURL = 0.8;
const MOST_BUBBLES = 40;

const mix = (from: number, to: number, share: number) => from + (to - from) * share;
const clamp = (value: number) => Math.max(0, Math.min(1, value));

export class Kraken {
  /** How bright each dot is, row by row. */
  dots = new Float32Array(0);
  columns = 0;
  private bands: number[] = Array(BANDS).fill(0);
  /** It comes up from below. */
  private risen = 0;
  /** How far it has pulled its arms in, to think. */
  private folded = 0;
  private reach = 0;
  private look = { x: 0, y: 0 };
  private bubbles: Bubble[] = [];

  /** Bubbles from its mouth, or from a place in dots. */
  blow(count: number, at = { x: this.columns / 2, y: ROWS * 0.55 }): void {
    for (let i = 0; i < count; i++)
      this.bubbles.push({
        x: at.x + (Math.random() - 0.5) * 14,
        y: at.y + (Math.random() - 0.5) * 4,
        speed: 5 + Math.random() * 8,
        size: 0.5 + Math.random() * 0.9,
        phase: Math.random() * 7,
      });
    this.bubbles.splice(0, this.bubbles.length - MOST_BUBBLES);
  }

  /** `passed` is in seconds. */
  step(columns: number, passed: number, { time, mood, bands, pointer }: Scene): void {
    if (columns !== this.columns) {
      this.columns = columns;
      this.dots = new Float32Array(columns * ROWS);
    }
    this.dots.fill(0);
    const follow = (value: number, target: number, seconds: number) =>
      mix(value, target, 1 - Math.exp(-passed / seconds));
    // Up at once with the voice, and slowly down.
    this.bands = this.bands.map((band, i) => follow(band, bands[i], bands[i] > band ? 0.05 : 0.24));
    this.risen = follow(this.risen, 1, 0.16);
    this.folded = follow(this.folded, mood === "writes" ? 1 : 0, 0.2);
    this.reach = follow(this.reach, pointer ? 1 : 0, 0.12);

    const loud = Math.max(...this.bands);
    const x = columns / 2;
    const y = 8 + Math.sin(time * 1.4) * 0.6 - loud * 1.2 + (1 - this.risen) * ROWS;
    const eyes = pointer ? { x: clamp((pointer.x - x) / 40 + 0.5) * 3 - 1.5, y: pointer.y > y + 2 ? 0.6 : -0.6 } : null;
    this.look.x = follow(this.look.x, eyes?.x ?? Math.sin(time * 0.6) * 0.8, 0.1);
    this.look.y = follow(this.look.y, eyes?.y ?? 0, 0.1);

    for (const side of [-1, 1]) for (let i = 0; i < BANDS; i++) this.drawTentacle(x, y, side, i, time, pointer);
    this.drawBubbles(passed, time);
    this.drawHead(x, y, loud, time);
  }

  /** A round dot of any size at any place, so that the figure moves smoothly between the dots. */
  private stamp(x: number, y: number, radius: number, light: number): void {
    for (let row = Math.max(0, Math.ceil(y - radius - 1)); row <= Math.min(ROWS - 1, y + radius + 1); row++)
      for (
        let column = Math.max(0, Math.ceil(x - radius - 1));
        column <= Math.min(this.columns - 1, x + radius + 1);
        column++
      ) {
        const amount = clamp(radius + 0.6 - Math.hypot(column - x, row - y)) * light;
        const at = row * this.columns + column;
        if (amount > this.dots[at]) this.dots[at] = amount;
      }
  }

  private drawTentacle(x: number, y: number, side: number, i: number, time: number, pointer: Scene["pointer"]): void {
    const { reach, waves, speed, phase, end } = TENTACLES[i];
    const band = this.bands[i];
    const room = this.columns / 2 - 8;
    const length = room * reach * mix(mix(0.62, 1, band), 0.42, this.folded);
    const height = mix(0.9 + band * 5.5, 1.5, this.folded);
    // Fewer where there is little room, or it would only be a tangle.
    const bends = waves * Math.min(1, 0.3 + length / 60);
    const steps = Math.ceil(length * 1.6);
    for (let step = 0; step <= steps; step++) {
      const u = step / steps;
      const wave = Math.sin(u * bends * Math.PI * 2 - time * mix(speed, 4.5, this.folded) + phase + side * 0.5);
      let px = x + side * (3 + i + u * length);
      let py = mix(y + 5, ROWS * end + (1 - this.risen) * ROWS, Math.min(1, u * 2.5) ** 0.7);
      py += wave * height * Math.min(1, u * 3);
      if (u > CURL) {
        const turn = ((u - CURL) / (1 - CURL)) * 4.4;
        px -= side * 2.4 * (1 - Math.cos(turn));
        py -= 2.4 * Math.sin(turn) * (i % 2 ? 1 : -1);
      }
      if (pointer) py += (pointer.y - py) * 0.75 * this.reach * Math.exp(-(((px - pointer.x) / 13) ** 2));
      // While it thinks, light runs from the head to the tips.
      const pulse = this.folded * Math.max(0, Math.cos(u * 5 - time * 8)) ** 4;
      const light = Math.max(mix(0.5, 1, band) * mix(1, 0.7, u), pulse);
      this.stamp(px, Math.min(ROWS - 0.6 + (1 - this.risen) * ROWS, Math.max(0.2, py)), mix(1.5, 0.35, u), light);
    }
  }

  private drawBubbles(passed: number, time: number): void {
    for (const bubble of this.bubbles) {
      bubble.y -= bubble.speed * passed;
      this.stamp(bubble.x + Math.sin(time * 3 + bubble.phase) * 1.2, bubble.y, bubble.size, clamp(bubble.y / 6) * 0.8);
    }
    this.bubbles = this.bubbles.filter(({ y }) => y > 0);
  }

  private drawHead(x: number, y: number, loud: number, time: number): void {
    const width = HEAD.width + loud * 1.6;
    const height = HEAD.height + loud * 0.8;
    // Closed for a moment now and then, and while it thinks.
    const open = this.folded > 0.5 || time % 4.2 < 0.14 ? 0.5 : 2 + loud * 0.6;
    // On whole dots, or they would blur.
    const eyes = [-4, 4].map((side) => Math.round(x + side + this.look.x));
    const eyeRow = Math.round(y + 1 + this.look.y);
    for (let row = Math.max(0, Math.floor(y - height - 1)); row < Math.min(ROWS, y + height + 1); row++)
      for (let column = Math.floor(x - width - 1); column <= x + width + 1; column++) {
        if (column < 0 || column >= this.columns) continue;
        const [dx, dy] = [column - x, row - y];
        // Round above, and narrower where the arms begin.
        const wide = width * (dy > 0 ? 1 - (dy / height) * 0.35 : 1);
        const far = Math.hypot(dx / wide, dy / height);
        // One dark dot around it, so that it stands before its arms.
        if (far > 1 + 1.3 / width) continue;
        const eye = eyes.some((eye) => Math.hypot((column - eye) / 1.6, (row - eyeRow) / open) < 1);
        this.dots[row * this.columns + column] = eye ? 0 : clamp((1 - far) * 9);
      }
  }
}
