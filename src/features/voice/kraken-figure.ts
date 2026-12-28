/**
 * The Kraken of the logo, as a field of dots that hears the user. The drawing itself is never
 * redrawn here, only bent: each dot looks up the place of the logo that has moved to it.
 * It only knows numbers, `VoiceKraken.vue` draws them.
 */

export const ROWS = 48;
/** One for each pair of arms, from low to high tones. */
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

/** How much of each place the logo covers, from 0 to 1. A square of `size` by `size`. */
export interface Drawing {
  size: number;
  cover: Float32Array;
}

interface Bubble {
  x: number;
  y: number;
  speed: number;
  size: number;
  phase: number;
}

// All places of the logo are in the units of `gem.svg`.
const LOGO_SIZE = 1024;
/** What of it is drawn, with a little room for the arms. */
const TOP = 158;
const BOTTOM = 838;
const LEFT = 60;
const RIGHT = 965;
const UNIT = (BOTTOM - TOP) / ROWS;
/** Where the arms meet. It stands in the middle. */
const HUB = { x: 510, y: 570 };
/** The head keeps its shape: all that is this close to the line from its top to its eyes. */
const HEAD = { top: 300, bottom: 480, radius: 92 };
/** They slant down to the middle. In the logo they are finer than a dot, so here they are drawn again, a little larger. */
const EYES = [
  { x: 467, y: 450, side: 1 },
  { x: 553, y: 450, side: -1 },
];
const SOCKET = { width: 62, height: 50 };
const EYE = { width: 30, height: 18, slant: 0.55 };

/** Where the end of each arm is, and the tones that it follows. */
const ARMS = [
  { x: 358, y: 283, band: 3, speed: 2.9, phase: 0.4 },
  { x: 732, y: 302, band: 3, speed: 3.1, phase: 2.6 },
  { x: 817, y: 434, band: 0, speed: 1.9, phase: 4.4 },
  { x: 756, y: 663, band: 1, speed: 2.3, phase: 1.2 },
  { x: 612, y: 748, band: 2, speed: 2.7, phase: 3.3 },
  { x: 455, y: 712, band: 2, speed: 2.6, phase: 5.6 },
  { x: 238, y: 675, band: 1, speed: 2.2, phase: 2 },
  { x: 165, y: 422, band: 0, speed: 2, phase: 0 },
]
  .map((arm) => ({ ...arm, angle: Math.atan2(arm.y - HUB.y, arm.x - HUB.x) }))
  .sort((a, b) => a.angle - b.angle);
const TURN = Math.PI * 2;
/** How far the end of an arm swims. Much more would tear the drawing. */
const SWIM = { quiet: 9, loud: 36 };
const MOST_BUBBLES = 40;

const mix = (from: number, to: number, share: number) => from + (to - from) * share;
const clamp = (value: number) => Math.max(0, Math.min(1, value));
const smooth = (share: number) => share * share * (3 - 2 * share);

export class Kraken {
  /** How bright each dot is, row by row. */
  dots = new Float32Array(0);
  columns = 0;
  /** Nothing but bubbles is there without it. */
  drawing: Drawing | null = null;
  private bands: number[] = Array(BANDS).fill(0);
  /** It comes up from below. */
  private risen = 0;
  /** How far it has pulled its arms in, to think. */
  private folded = 0;
  private reach = 0;
  private look = 0;
  private bubbles: Bubble[] = [];

  /** Bubbles from between its arms, or from a place in dots. */
  blow(count: number, at = { x: this.columns / 2, y: ROWS * 0.6 }): void {
    for (let i = 0; i < count; i++)
      this.bubbles.push({
        x: at.x + (Math.random() - 0.5) * 70,
        y: at.y + (Math.random() - 0.5) * 8,
        speed: 10 + Math.random() * 16,
        size: 0.6 + Math.random() * 1.2,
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
    this.folded = follow(this.folded, mood === "writes" ? 1 : 0, 0.2);
    this.reach = follow(this.reach, pointer ? 1 : 0, 0.12);
    const toward = pointer ? clamp((pointer.x - columns / 2) / 80 + 0.5) * 2 - 1 : Math.sin(time * 0.6) * 0.5;
    this.look = follow(this.look, toward, 0.14);

    this.drawBubbles(passed, time);
    if (!this.drawing) return;
    this.risen = follow(this.risen, 1, 0.16);
    this.drawLogo(this.drawing, time, pointer);
  }

  private drawLogo(drawing: Drawing, time: number, pointer: Scene["pointer"]): void {
    const middle = this.columns / 2;
    const loud = Math.max(...this.bands);
    const rise = Math.sin(time * 1.4) * 5 + loud * 6 - (1 - this.risen) * (BOTTOM - TOP);
    const hand = pointer && { x: HUB.x + (pointer.x - middle) * UNIT, y: TOP + pointer.y * UNIT };
    // Closed for a moment now and then, and while it thinks.
    const isBlinking = this.folded > 0.5 || time % 4.2 < 0.14;
    const first = Math.max(0, Math.floor(middle + (LEFT - HUB.x) / UNIT));
    const last = Math.min(this.columns - 1, Math.ceil(middle + (RIGHT - HUB.x) / UNIT));

    for (let row = 0; row < ROWS; row++)
      for (let column = first; column <= last; column++) {
        let x = HUB.x + (column - middle) * UNIT;
        let y = TOP + (row + 0.5) * UNIT + rise;
        // The head leans to where it looks.
        x -= this.look * 16 * clamp((HUB.y - y) / 300);

        const fromHead = Math.hypot(x - HUB.x, y - Math.max(HEAD.top, Math.min(HEAD.bottom, y))) - HEAD.radius;
        const free = smooth(clamp(fromHead / 110));
        const far = Math.hypot(x - HUB.x, y - HUB.y);
        const out = free * clamp(far / 330);
        let light = 1;
        if (free > 0) {
          const { swing, band } = this.armsAt(Math.atan2(y - HUB.y, x - HUB.x), far, time);
          // Across the arm, and longer with its tone. Pulled in while it thinks.
          const across = (swing * out) / Math.max(far, 1);
          const along = 1 - out * (band * 0.07 - this.folded * 0.16);
          const [dx, dy] = [x - HUB.x, y - HUB.y];
          x = HUB.x + dx * along + dy * across;
          y = HUB.y + dy * along - dx * across;
          if (hand) {
            const pull = 0.4 * this.reach * out * Math.exp(-((x - hand.x) ** 2 + (y - hand.y) ** 2) / 120 ** 2);
            x -= (hand.x - x) * pull;
            y -= (hand.y - y) * pull;
          }
          // While it thinks, light runs from the head to the tips.
          const pulse = this.folded * Math.max(0, Math.cos(far / 60 - time * 7)) ** 3;
          light = mix(1, Math.max(mix(0.6, 1, band), pulse), free);
        }

        let cover = coverAt(drawing, x, y);
        for (const eye of EYES) {
          const [dx, dy] = [x - eye.x, y - eye.y];
          if (Math.hypot(dx / SOCKET.width, dy / SOCKET.height) > 1) continue;
          const isOpen =
            Math.hypot(dx / EYE.width, (dy - dx * eye.side * EYE.slant) / (EYE.height * (1 + loud * 0.3))) < 1;
          cover = isOpen && !isBlinking ? 0 : 1;
        }
        // Sharper than the soft edge of the small drawing.
        const amount = clamp((cover - 0.3) * 2.5) * light;
        const at = row * this.columns + column;
        // The figure stands before its bubbles.
        if (amount > this.dots[at] || cover > 0.3) this.dots[at] = amount;
      }
  }

  /** How the arms move in this direction. Between two of them, both count, so that nothing tears. */
  private armsAt(angle: number, far: number, time: number) {
    let next = ARMS.findIndex((arm) => arm.angle > angle);
    if (next < 0) next = 0;
    const [a, b] = [ARMS[(next + ARMS.length - 1) % ARMS.length], ARMS[next]];
    const between = (b.angle - a.angle + TURN) % TURN;
    const share = smooth(clamp(((angle - a.angle + TURN) % TURN) / between));
    const swing = ({ band, speed, phase }: (typeof ARMS)[number]) =>
      Math.sin(time * mix(speed, 4, this.folded) - far / 95 + phase) *
      mix(SWIM.quiet, SWIM.loud, this.bands[band] * (1 - this.folded));
    return { swing: mix(swing(a), swing(b), share), band: mix(this.bands[a.band], this.bands[b.band], share) };
  }

  private drawBubbles(passed: number, time: number): void {
    for (const bubble of this.bubbles) {
      bubble.y -= bubble.speed * passed;
      this.stamp(bubble.x + Math.sin(time * 3 + bubble.phase) * 2, bubble.y, bubble.size, clamp(bubble.y / 12) * 0.8);
    }
    this.bubbles = this.bubbles.filter(({ y }) => y > 0);
  }

  /** A round dot of any size at any place, so that it moves smoothly between the dots. */
  private stamp(x: number, y: number, radius: number, light: number): void {
    const end = { row: Math.min(ROWS - 1, y + radius + 1), column: Math.min(this.columns - 1, x + radius + 1) };
    for (let row = Math.max(0, Math.ceil(y - radius - 1)); row <= end.row; row++)
      for (let column = Math.max(0, Math.ceil(x - radius - 1)); column <= end.column; column++) {
        const amount = clamp(radius + 0.6 - Math.hypot(column - x, row - y)) * light;
        const at = row * this.columns + column;
        if (amount > this.dots[at]) this.dots[at] = amount;
      }
  }
}

function coverAt({ size, cover }: Drawing, x: number, y: number): number {
  const across = (x / LOGO_SIZE) * size - 0.5;
  const down = (y / LOGO_SIZE) * size - 0.5;
  const [column, row] = [Math.floor(across), Math.floor(down)];
  if (column < 0 || row < 0 || column >= size - 1 || row >= size - 1) return 0;
  const at = row * size + column;
  const share = across - column;
  return mix(mix(cover[at], cover[at + 1], share), mix(cover[at + size], cover[at + size + 1], share), down - row);
}
