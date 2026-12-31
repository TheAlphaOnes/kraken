<script setup lang="ts">
import { computed, inject, onUnmounted, shallowRef, watch } from "vue";
import { PAGE_SHOWN } from "../../lib/page-shown";
import type { Rhythm } from "./conversation";

/** Drawn with the dots of Braille, like the kraken of the app. */
const { rhythm } = defineProps<{ rhythm: Rhythm | "swim" }>();

const COLUMNS = 6;
const ROWS = 4;
/** The way around a square of four by four dots, clockwise. */
// prettier-ignore
const RING = [
  [0, 0], [1, 0], [2, 0], [3, 0], [3, 1], [3, 2], [3, 3], [2, 3], [1, 3], [0, 3], [0, 2], [0, 1],
];
const TAIL = 5;
/** A subagent has a smaller loader than a session. */
const columns = computed(() => (rhythm === "swim" ? 4 : COLUMNS));
const frames = computed(() => (rhythm === "swim" ? RING.length : 18));
const FRAME_TIME = 80;
/** The bit of each dot in a Braille letter, by column and row. */
const BITS = [
  [0x01, 0x02, 0x04, 0x40],
  [0x08, 0x10, 0x20, 0x80],
];

/** Whether a dot is there. `time` goes from 0 to 1 in one round. */
const SHAPES: Record<Rhythm | "swim", (column: number, row: number, time: number) => boolean> = {
  // Sways like an arm of the kraken.
  think: (column, row, time) => row === Math.round(1.5 + 1.5 * Math.sin((column / COLUMNS + time) * 2 * Math.PI)),
  // Fills up from the left, like a line of text.
  write: (column, row, time) => column * ROWS + row <= time * COLUMNS * ROWS,
  // A slanted band that passes by.
  work: (column, row, time) => (column + row + (1 - time) * 9) % 9 < 3,
  // A line that rests, because it is the user's turn.
  wait: (_, row, time) => row === (time < 0.5 ? 1 : 2),
  // A small one that swims in a circle, with its tail behind it.
  swim: (column, row, time) => {
    const place = RING.findIndex(([x, y]) => x === column && y === row);
    const head = Math.round(time * RING.length);
    return place >= 0 && (head - place + RING.length) % RING.length < TAIL;
  },
};

function draw(shape: (typeof SHAPES)[Rhythm], columns: number, time: number): string {
  let text = "";
  for (let left = 0; left < columns; left += 2) {
    let bits = 0;
    BITS.forEach((rows, side) => rows.forEach((bit, row) => (bits |= shape(left + side, row, time) ? bit : 0)));
    text += String.fromCharCode(0x2800 + bits);
  }
  return text;
}

const frame = shallowRef(0);
const text = computed(() => draw(SHAPES[rhythm], columns.value, (frame.value % frames.value) / frames.value));

// It shows that work goes on, so only the system can stop it, not the setting.
if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
  let timer: number | undefined;
  const shown = inject(PAGE_SHOWN, null);
  watch(
    () => shown?.value ?? true,
    (isShown) => {
      window.clearInterval(timer);
      if (isShown) timer = window.setInterval(() => frame.value++, FRAME_TIME);
    },
    { immediate: true },
  );
  onUnmounted(() => window.clearInterval(timer));
}
</script>

<template>
  <span class="loader" :class="{ waits: rhythm === 'wait' }" aria-hidden="true">{{ text }}</span>
</template>

<style scoped>
.loader {
  flex: none;
  color: var(--text-running);
  font-family: var(--font-mono);
  line-height: 1;
}

.waits {
  color: var(--text-warning);
}
</style>
