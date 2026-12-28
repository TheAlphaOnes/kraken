<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef } from "vue";
import { isMotionOff } from "../../ui/motion";
import { useVoiceStore } from "./voice-store";

/** What the microphone hears, drawn with dots like the kraken of the app. It moves on to the left, and the dots swell under the pointer. */
const { state } = defineProps<{ state: "opens" | "hears" | "writes" }>();

const voice = useVoiceStore();
const canvas = useTemplateRef<HTMLCanvasElement>("canvas");

/** Between two dots, in pixels. */
const STEP = 5;
const ROWS = 5;
const MIDDLE = (ROWS - 1) / 2;
/** One column stands for this long, in milliseconds. */
const COLUMN_TIME = 50;
/** How far the pointer reaches. */
const REACH = 26;

/** The newest first. */
let levels: number[] = [];
/** Heard, but not drawn yet. The sound comes in blocks, and the wave moves evenly. */
let waiting: number[] = [];
let shift = 0;
let last = 0;
let frame = 0;
let pointer: { x: number; y: number } | null = null;
/** Grows and falls smoothly. */
let glow = 0;

const stopListening = voice.onLevel((level) => waiting.push(level));

function move(time: number): void {
  const passed = Math.min(100, time - last);
  last = time;
  if (state === "hears") {
    // A little faster when it is behind.
    shift += (passed / COLUMN_TIME) * (waiting.length > 3 ? 1.5 : 1);
    while (shift >= 1) {
      if (waiting.length === 0) {
        shift = 1;
        break;
      }
      levels.unshift(waiting.shift()!);
      shift--;
    }
  }
  glow += ((pointer ? 1 : 0) - glow) * Math.min(1, passed / 90);
}

/** From 0 to 1, how loud the column shows. */
function levelAt(column: number, count: number, time: number): number {
  if (state === "hears") return levels[column] ?? 0;
  // What was heard sinks, and a swell passes through it from left to right.
  const old = (levels[column] = (levels[column] ?? 0) * 0.9);
  const place = state === "writes" ? 1 - ((time / 1300) % 1) * 1.4 + 0.2 : 0.5;
  const far = (column / count - place) / 0.09;
  return Math.max(old, (state === "writes" ? 0.75 : 0.2 + 0.2 * Math.sin(time / 300)) * Math.exp(-far * far));
}

let colors = { on: "", off: "" };

function draw(time: number): void {
  frame = requestAnimationFrame(draw);
  const element = canvas.value;
  const context = element?.getContext("2d");
  if (!element || !context) return;
  move(time);
  const { clientWidth: width, clientHeight: height } = element;
  const scale = window.devicePixelRatio;
  if (element.width !== Math.round(width * scale) || element.height !== Math.round(height * scale)) {
    element.width = Math.round(width * scale);
    element.height = Math.round(height * scale);
  }
  context.setTransform(scale, 0, 0, scale, 0, 0);
  context.clearRect(0, 0, width, height);

  const count = Math.ceil(width / STEP) + 1;
  levels.length = Math.min(levels.length, count);
  const offset = state === "hears" && !isMotionOff() ? shift : 0;
  for (let column = 0; column < count; column++) {
    const x = width - (column + offset) * STEP;
    const level = levelAt(column, count, time);
    // Fades out at both ends.
    const edge = Math.min(1, Math.max(0, x / 60), Math.max(0, (width - x) / 6));
    for (let row = 0; row < ROWS; row++) {
      const y = height / 2 + (row - MIDDLE) * STEP;
      let amount = Math.max(0, Math.min(1, level * (MIDDLE + 1.2) - Math.abs(row - MIDDLE)));
      if (pointer && glow > 0.01) {
        const near = 1 - Math.hypot(x - pointer.x, y - pointer.y) / REACH;
        amount = Math.max(amount, near * glow);
      }
      if (amount <= 0 && row !== MIDDLE) continue;
      context.globalAlpha = edge * (0.35 + 0.65 * amount);
      context.fillStyle = amount > 0.05 ? colors.on : colors.off;
      context.beginPath();
      context.arc(x, y, 0.8 + amount * 1.1, 0, 7);
      context.fill();
    }
  }
}

const point = ({ offsetX: x, offsetY: y }: PointerEvent) => (pointer = { x, y });

onMounted(() => {
  const style = getComputedStyle(canvas.value!);
  colors = { on: style.getPropertyValue("--accent-text"), off: style.getPropertyValue("--text-tertiary") };
  last = performance.now();
  frame = requestAnimationFrame(draw);
});
onBeforeUnmount(() => {
  stopListening();
  cancelAnimationFrame(frame);
});
</script>

<template>
  <canvas ref="canvas" class="wave" aria-hidden="true" @pointermove="point" @pointerleave="pointer = null" />
</template>

<style scoped>
.wave {
  display: block;
  width: 100%;
  height: 100%;
}
</style>
