<script setup lang="ts">
import { computed } from "vue";

/** The first letter of a name on a color of its own, so that the eye finds a thing again in a list. */
const { name, state } = defineProps<{
  name: string;
  /** A dot at the corner. */
  state?: "works" | "fails" | "off";
}>();

const COLORS = ["--text-running", "--text-success", "--text-warning", "--accent-text", "--text-secondary"];
const letter = computed(
  () =>
    name
      .replace(/[^\p{L}\p{N}]/gu, "")
      .charAt(0)
      .toUpperCase() || "?",
);
const color = computed(() => {
  const sum = [...name].reduce((sum, letter) => (sum * 31 + letter.charCodeAt(0)) % 9973, 7);
  return `var(${COLORS[sum % COLORS.length]})`;
});
</script>

<template>
  <span class="tile" :class="state" :style="{ '--tile': color }" aria-hidden="true">
    {{ letter }}<span v-if="state" class="state" />
  </span>
</template>

<style scoped>
.tile {
  position: relative;
  display: grid;
  flex: none;
  place-items: center;
  width: 32px;
  height: 32px;
  border-radius: var(--radius-medium);
  background: color-mix(in srgb, var(--tile) 15%, transparent);
  color: var(--tile);
  font-size: 14px;
  font-weight: 600;
}

.tile.off {
  background: var(--bg-hover);
  color: var(--text-tertiary);
}

.state {
  position: absolute;
  right: -2px;
  bottom: -2px;
  width: 8px;
  height: 8px;
  border: 2px solid var(--bg-panel);
  border-radius: 50%;
  background: var(--border-strong);
  box-sizing: content-box;
}

.works > .state {
  background: var(--text-success);
}

.fails > .state {
  background: var(--text-warning);
}
</style>
