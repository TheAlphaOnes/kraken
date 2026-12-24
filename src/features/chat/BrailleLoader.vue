<script setup lang="ts">
import { computed, onUnmounted, shallowRef } from "vue";
import type { Rhythm } from "./conversation";

/** Drawn with the dots of Braille, like the kraken of the app. */
const { rhythm } = defineProps<{ rhythm: Rhythm }>();

const COLUMNS = 6;
const ROWS = 4;
const FRAMES = 18;
const FRAME_TIME = 80;
/** The bit of each dot in a Braille letter, by column and row. */
const BITS = [
  [0x01, 0x02, 0x04, 0x40],
  [0x08, 0x10, 0x20, 0x80],
];

/** Whether a dot is there. `time` goes from 0 to 1 in one round. */
const SHAPES: Record<Rhythm, (column: number, row: number, time: number) => boolean> = {
  // Sways like an arm of the kraken.
  think: (column, row, time) => row === Math.round(1.5 + 1.5 * Math.sin((column / COLUMNS + time) * 2 * Math.PI)),
  // Fills up from the left, like a line of text.
  write: (column, row, time) => column * ROWS + row <= time * COLUMNS * ROWS,
  // A slanted band that passes by.
  work: (column, row, time) => (column + row + (1 - time) * 9) % 9 < 3,
  // A line that rests, because it is the user's turn.
  wait: (_, row, time) => row === (time < 0.5 ? 1 : 2),
};

function draw(shape: (typeof SHAPES)[Rhythm], time: number): string {
  let text = "";
  for (let left = 0; left < COLUMNS; left += 2) {
    let bits = 0;
    BITS.forEach((rows, side) => rows.forEach((bit, row) => (bits |= shape(left + side, row, time) ? bit : 0)));
    text += String.fromCharCode(0x2800 + bits);
  }
  return text;
}

const frame = shallowRef(0);
const text = computed(() => draw(SHAPES[rhythm], frame.value / FRAMES));

// It shows that work goes on, so only the system can stop it, not the setting.
if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
  const timer = window.setInterval(() => (frame.value = (frame.value + 1) % FRAMES), FRAME_TIME);
  onUnmounted(() => window.clearInterval(timer));
}
</script>

<template>
  <span class="loader" aria-hidden="true">{{ text }}</span>
</template>

<style scoped>
.loader {
  flex: none;
  font-family: var(--font-mono);
  line-height: 1;
}
</style>
