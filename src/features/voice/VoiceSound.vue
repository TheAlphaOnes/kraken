<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef } from "vue";
import { isMotionOff } from "../../ui/motion";
import { BANDS, type Mood } from "./kraken-figure";
import { useVoiceStore } from "./voice-store";

/** The voice of the user in one line of dots: low tones in the middle, high ones at both ends. */
const { mood } = defineProps<{ mood: Mood }>();

const voice = useVoiceStore();
const canvas = useTemplateRef<HTMLCanvasElement>("canvas");

/** Between two dots, in pixels. */
const STEP = 3;
/** Odd, so that one stands in the middle. */
const COLUMNS = 23;
const ROWS = 7;
const WIDTH = COLUMNS * STEP;
const HEIGHT = ROWS * STEP;
const MIDDLE = (COLUMNS - 1) / 2;
/** The sound comes in blocks of two parts, each this long in milliseconds. */
const PART = 50;
/** How fast a column follows, in parts of the way per second. It rises at once and falls softly. */
const RISE = 28;
const FALL = 9;

const silence: number[] = Array(BANDS).fill(0);
const heights: number[] = Array(MIDDLE + 1).fill(0);
let waiting: number[][] = [];
let bands = silence;
let nextPart = 0;
let last = 0;
let frame = 0;

const stopListening = voice.onSound((heard) => waiting.push(heard));

/** How loud it is so many columns from the middle. */
function loudnessAt(distance: number): number {
  const place = (distance / MIDDLE) * (BANDS - 1);
  const band = Math.min(BANDS - 2, Math.floor(place));
  const loudness = bands[band] + (bands[band + 1] - bands[band]) * (place - band);
  // Lower at the ends, so that it closes softly.
  return loudness * (1 - 0.55 * (distance / MIDDLE) ** 2);
}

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
  const passed = Math.min(0.1, (now - last) / 1000);
  last = now;
  const scale = window.devicePixelRatio;
  if (element.width !== Math.round(WIDTH * scale)) {
    element.width = Math.round(WIDTH * scale);
    element.height = Math.round(HEIGHT * scale);
  }
  context.setTransform(scale, 0, 0, scale, 0, 0);
  context.clearRect(0, 0, WIDTH, HEIGHT);
  context.fillStyle = getComputedStyle(element).color;

  heights.forEach((height, distance) => {
    const wanted = loudnessAt(distance);
    const speed = wanted > height ? RISE : FALL;
    heights[distance] += (wanted - height) * (1 - Math.exp(-speed * passed));
  });
  for (let column = 0; column < COLUMNS; column++) {
    const distance = Math.abs(column - MIDDLE);
    // While the text is written, a light goes from the middle to both ends.
    const light = mood === "writes" && !isMotionOff() ? Math.max(0, Math.cos(now / 260 - distance * 0.45)) ** 3 : 0;
    const reach = heights[distance] * ((ROWS - 1) / 2);
    for (let row = 0; row < ROWS; row++) {
      const away = Math.abs(row - (ROWS - 1) / 2);
      // The line in the middle stays, so that the place never looks empty.
      const shade = Math.max(away === 0 ? 0.3 + 0.7 * light : 0, Math.min(1, reach - away + 0.5));
      if (shade <= 0.02) continue;
      context.globalAlpha = shade;
      context.beginPath();
      context.arc((column + 0.5) * STEP, (row + 0.5) * STEP, 0.7 + 0.45 * shade, 0, 7);
      context.fill();
    }
  }
}

onMounted(() => {
  last = performance.now();
  frame = requestAnimationFrame(draw);
});
onBeforeUnmount(() => {
  stopListening();
  cancelAnimationFrame(frame);
});
</script>

<template>
  <canvas ref="canvas" class="sound" :style="{ width: `${WIDTH}px`, height: `${HEIGHT}px` }" aria-hidden="true" />
</template>

<style scoped>
.sound {
  flex: none;
  color: var(--accent-text);
}
</style>
