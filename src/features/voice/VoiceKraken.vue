<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef, watch } from "vue";
import logo from "../../assets/brand/gem.svg";
import { isMotionOff } from "../../ui/motion";
import { BANDS, Kraken, ROWS, type Mood } from "./kraken-figure";
import { useVoiceStore } from "./voice-store";

/** The Kraken of the logo hears the user: each pair of arms swims to one range of tones. It looks at the pointer, and blows bubbles for new words. */
const { mood, words } = defineProps<{ mood: Mood; words: number }>();

const voice = useVoiceStore();
const canvas = useTemplateRef<HTMLCanvasElement>("canvas");

/** Between two dots, in pixels. */
const STEP = 3;
/** The dots stand in cells of 2 by 4, as in Braille, with a little more room between them. */
const GAP = 1;
const placeX = (column: number) => column * STEP + Math.floor(column / 2) * GAP + 1.5;
const placeY = (row: number) => row * STEP + Math.floor(row / 4) * GAP + 1.5;
/** Of so many kinds of brightness, each is painted at once. */
const SHADES = 8;
/** About two of its points for each dot, so that the thin arms stay whole. */
const LOGO_POINTS = 150;
const HEIGHT = Math.ceil(placeY(ROWS));
/** The sound comes in blocks of two parts, each this long in milliseconds. */
const PART = 50;

const kraken = new Kraken();
const silence: number[] = Array(BANDS).fill(0);
let waiting: number[][] = [];
let bands = silence;
let nextPart = 0;
let last = 0;
let frame = 0;
let pointer: { x: number; y: number } | null = null;

const stopListening = voice.onSound((heard) => waiting.push(heard));
watch(
  () => words,
  (now, before) => now > before && !isMotionOff() && kraken.blow(3),
);

function draw(now: number): void {
  frame = requestAnimationFrame(draw);
  const element = canvas.value;
  const context = element?.getContext("2d");
  if (!element || !context || element.clientWidth === 0) return;
  if (mood !== "hears") bands = silence;
  else if (now >= nextPart && waiting.length > 0) {
    // After a delay, only the newest sound counts.
    waiting = waiting.slice(-3);
    bands = waiting.shift()!;
    nextPart = now + PART;
  }
  const width = element.clientWidth;
  const scale = window.devicePixelRatio;
  if (element.width !== Math.round(width * scale) || element.height !== Math.round(HEIGHT * scale)) {
    element.width = Math.round(width * scale);
    element.height = Math.round(HEIGHT * scale);
  }
  const columns = Math.floor(width / (STEP + GAP / 2)) - 1;
  // Without animations it stays in its place, and only its arms show how loud it is.
  const time = isMotionOff() ? 1 : now / 1000;
  kraken.step(columns, Math.min(0.1, (now - last) / 1000), { time, mood, bands, pointer });
  last = now;

  context.setTransform(scale, 0, 0, scale, 0, 0);
  context.clearRect(0, 0, width, HEIGHT);
  context.fillStyle = getComputedStyle(element).color;
  const shades = Array.from({ length: SHADES + 1 }, () => new Path2D());
  for (let row = 0; row < ROWS; row++)
    for (let column = 0; column < columns; column++) {
      const shade = Math.round(kraken.dots[row * columns + column] * SHADES);
      if (shade === 0) continue;
      const [x, y, radius] = [placeX(column), placeY(row), 0.6 + (0.65 * shade) / SHADES];
      shades[shade].moveTo(x + radius, y);
      shades[shade].arc(x, y, radius, 0, 7);
    }
  shades.forEach((path, shade) => {
    context.globalAlpha = 0.2 + (0.8 * shade) / SHADES;
    context.fill(path);
  });
}

/** The logo itself, so that it is the same character everywhere. */
async function readLogo() {
  const image = new Image();
  image.src = logo;
  await image.decode();
  const paper = new OffscreenCanvas(LOGO_POINTS, LOGO_POINTS).getContext("2d")!;
  paper.drawImage(image, 0, 0, LOGO_POINTS, LOGO_POINTS);
  const { data } = paper.getImageData(0, 0, LOGO_POINTS, LOGO_POINTS);
  const cover = Float32Array.from({ length: LOGO_POINTS ** 2 }, (_, i) => data[i * 4 + 3] / 255);
  kraken.drawing = { size: LOGO_POINTS, cover };
}

const point = (event: PointerEvent | null) => (pointer = event && placeOf(event));
const placeOf = ({ offsetX, offsetY }: PointerEvent) => ({
  x: offsetX / (STEP + GAP / 2),
  y: offsetY / (STEP + GAP / 4),
});

onMounted(() => {
  last = performance.now();
  frame = requestAnimationFrame(draw);
  // The words next to it also tell that the microphone is on.
  readLogo().catch((reason) => console.error("Could not draw the Kraken.", reason));
});
onBeforeUnmount(() => {
  stopListening();
  cancelAnimationFrame(frame);
});
</script>

<template>
  <!-- The focus stays in the message. -->
  <canvas
    ref="canvas"
    class="kraken"
    :style="{ '--height': `${HEIGHT}px` }"
    aria-hidden="true"
    @pointermove="point"
    @pointerleave="point(null)"
    @pointerdown.prevent="!isMotionOff() && kraken.blow(12, placeOf($event))"
  />
</template>

<style scoped>
.kraken {
  display: block;
  width: 100%;
  height: var(--height);
  color: var(--accent-text);
  animation: open 0.28s var(--ease-out);
}

@keyframes open {
  from {
    height: 0;
  }
}
</style>
