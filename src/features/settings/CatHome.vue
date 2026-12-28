<script setup lang="ts">
import { computed, shallowRef, useId, useTemplateRef } from "vue";
import { useSettingsStore, type CatPlace } from "../../lib/settings";
import { storeToRefs } from "pinia";

/** A small picture of the window, with the cat in it. The user drops it where it shall live, or clicks a place. */
const { catPlace: home } = storeToRefs(useSettingsStore());

/** `x` is the middle, in percent. `floor` is where its feet stand, in pixels from the top. */
const SPOTS: readonly { value: CatPlace; label: string; x: number; floor: number }[] = [
  { value: "name", label: "Beside the name of the app", x: 15, floor: 38 },
  { value: "sessions", label: "Above the sessions", x: 15, floor: 82 },
  { value: "left", label: "At the bottom left", x: 13, floor: 224 },
  { value: "title", label: "Beside the title of the chat", x: 60, floor: 38 },
  { value: "message", label: "On the message box", x: 50, floor: 124 },
  { value: "tabs", label: "Beside the open files", x: 64, floor: 188 },
  { value: "bar", label: "In the bottom bar", x: 50, floor: 224 },
  { value: "right", label: "At the bottom right", x: 88, floor: 224 },
];
/** How far the pointer moves before a press carries the cat. */
const GRIP = 4;

const name = useId();
const picture = useTemplateRef<HTMLElement>("picture");
const spot = computed(() => SPOTS.find(({ value }) => value === home.value) ?? SPOTS[0]);
/** Where it is in the hand, in pixels of the picture. */
const hand = shallowRef<{ x: number; y: number } | null>(null);
const target = shallowRef<CatPlace | null>(null);
const shown = computed(() => SPOTS.find(({ value }) => value === target.value) ?? spot.value);

let end: (() => void) | null = null;
function press(event: PointerEvent): void {
  if (event.button !== 0 || end) return;
  const start = { x: event.clientX, y: event.clientY };
  const move = ({ clientX, clientY }: PointerEvent) => {
    if (!picture.value || (!hand.value && Math.hypot(clientX - start.x, clientY - start.y) < GRIP)) return;
    const { left, top, width, height } = picture.value.getBoundingClientRect();
    const x = Math.max(0, Math.min(width, clientX - left));
    const y = Math.max(0, Math.min(height, clientY - top));
    hand.value = { x, y };
    const far = (spot: (typeof SPOTS)[number]) => Math.hypot((spot.x / 100) * width - x, spot.floor - 16 - y);
    target.value = SPOTS.reduce((best, spot) => (far(spot) < far(best) ? spot : best)).value;
  };
  const drop = () => {
    if (target.value) home.value = target.value;
    end?.();
  };
  const handleKey = (event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    end?.();
  };
  end = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", drop);
    window.removeEventListener("pointercancel", cancel);
    window.removeEventListener("keydown", handleKey, true);
    [hand.value, target.value, end] = [null, null, null];
  };
  const cancel = () => end?.();
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", drop);
  window.addEventListener("pointercancel", cancel);
  window.addEventListener("keydown", handleKey, true);
}
</script>

<template>
  <div class="home">
    <fieldset ref="picture" class="window" aria-label="Where the cat lives">
      <span class="side left" aria-hidden="true"
        ><i class="word" /><i class="word low" /><i class="word" /><i class="word"
      /></span>
      <span class="side right" aria-hidden="true" />
      <span class="word title" aria-hidden="true" />
      <span class="box" aria-hidden="true" />
      <span class="tabs" aria-hidden="true"><i class="word" /><i class="word" /></span>
      <span class="bar" aria-hidden="true" />

      <label
        v-for="{ value, label, x, floor } in SPOTS"
        :key="value"
        class="spot"
        :class="{ target: target === value }"
        :style="{ left: `${x}%`, top: `${floor}px` }"
        :title="label"
      >
        <input v-model="home" class="input" type="radio" :name="name" :value="value" :aria-label="label" />
      </label>
      <span
        class="cat"
        :class="{ carried: hand }"
        :style="
          hand ? { left: `${hand.x}px`, top: `${hand.y + 24}px` } : { left: `${spot.x}%`, top: `${spot.floor}px` }
        "
        @pointerdown.prevent="press"
      />
    </fieldset>
    <p class="where" role="status">{{ shown.label }}</p>
  </div>
</template>

<style scoped>
.home {
  display: grid;
  gap: var(--space-2);
  padding-block: var(--space-2) 10px;
}

.window {
  position: relative;
  height: 232px;
  min-width: 0;
  margin: 0;
  padding: 0;
  overflow: hidden;
  border: 0;
  border-radius: var(--radius-large);
  background: var(--bg-hover);
}

/* The parts of the window, only as much as is needed to know them. */
.side,
.word,
.box,
.tabs,
.bar {
  position: absolute;
  pointer-events: none;
}

.side {
  inset-block: 0;
  width: 25%;
  background: var(--bg-hover);
}

.left {
  left: 0;
}

.right {
  right: 0;
}

.word {
  width: 36px;
  height: 5px;
  border-radius: 3px;
  background: var(--border-strong);
  opacity: 0.6;
}

.left .word {
  left: 12px;
  width: 24px;
}

.left .word:nth-child(1) {
  top: 26px;
}

.left .word:nth-child(n + 2) {
  width: 62%;
}

.left .word:nth-child(2) {
  top: 94px;
}

.left .word:nth-child(3) {
  top: 110px;
  width: 48%;
}

.left .word:nth-child(4) {
  top: 126px;
}

.title {
  top: 26px;
  left: calc(25% + 14px);
}

.box {
  top: 124px;
  left: 30%;
  width: 40%;
  height: 26px;
  border-radius: var(--radius-medium);
  background: var(--bg-selected);
}

.tabs {
  top: 176px;
  left: calc(25% + 14px);
  display: flex;
  gap: var(--space-2);
}

.tabs .word {
  position: static;
}

.bar {
  right: 25%;
  bottom: 7px;
  left: 25%;
  height: 1px;
  background: var(--border-strong);
}

.spot {
  position: absolute;
  width: 48px;
  height: 36px;
  border-radius: var(--radius-small);
  transform: translate(-50%, -100%);
}

/* The floor that it can stand on. */
.spot::after {
  content: "";
  position: absolute;
  inset: auto 6px 0;
  height: 2px;
  border-radius: 1px;
  background: var(--border-strong);
  transition: background-color var(--duration-fast) var(--ease-out);
}

.spot:hover::after,
.spot.target::after,
.spot:has(:checked)::after {
  background: var(--accent-text);
}

.spot:has(:focus-visible) {
  outline: 2px solid var(--focus-ring);
}

.input {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  margin: 0;
  opacity: 0;
}

/* The same drawings as the real one. The lower two lines of each are empty. */
.cat {
  position: absolute;
  width: 32px;
  height: 32px;
  background: url("../../assets/neko/neko.gif") -96px -96px no-repeat;
  image-rendering: pixelated;
  cursor: grab;
  touch-action: none;
  transform: translate(-50%, calc(-100% + 1px));
  transition:
    left 0.28s var(--ease-out),
    top 0.28s var(--ease-out);
}

/* Its legs hang down. */
.cat.carried {
  background-position: -192px -96px;
  cursor: grabbing;
  transition: none;
}

.where {
  margin: 0;
  color: var(--text-tertiary);
  font-size: 12px;
}
</style>
