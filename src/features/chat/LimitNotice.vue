<script setup lang="ts">
import { computed } from "vue";
import { Refresh } from "reicon-vue";
import { resetText, shortReset } from "./agents/limits-store";
import type { LimitWindow } from "./conversation";

/** Said before the agent stops in the middle of the work: what is left, and when it starts again. */
const { agent, window } = defineProps<{ agent: string; window: LimitWindow }>();
const emit = defineEmits<{ openUsage: [] }>();

/** So little is left that the next reply can be cut off. */
const ALMOST_USED = 97;
const RADIUS = 5;
const LENGTH = 2 * Math.PI * RADIUS;

/** Some agents tell only the amount. */
const isReached = computed(() => window.isReached || window.used >= 100);
const left = computed(() => (isReached.value ? 0 : Math.max(1, Math.ceil(100 - window.used))));
const text = computed(() =>
  [
    `${agent}, ${window.name}: ${isReached.value ? "limit reached" : `${left.value}% left`}.`,
    resetText(window),
    "Show usage.",
  ]
    .filter(Boolean)
    .join(" "),
);
</script>

<template>
  <button
    type="button"
    class="limit"
    :class="{ almost: isReached || window.used >= ALMOST_USED }"
    :aria-label="text"
    :title="text"
    @click="emit('openUsage')"
  >
    <!-- Empties as less is left. -->
    <svg class="ring" viewBox="0 0 14 14" width="14" height="14" aria-hidden="true">
      <circle class="track" cx="7" cy="7" :r="RADIUS" />
      <circle
        v-if="left > 0"
        class="fill"
        cx="7"
        cy="7"
        :r="RADIUS"
        :stroke-dasharray="LENGTH"
        :stroke-dashoffset="LENGTH * (1 - left / 100)"
      />
    </svg>
    <span class="left">{{ left }}%</span>
    <span v-if="window.resetsAt" class="reset"><Refresh :size="12" aria-hidden="true" />{{ shortReset(window) }}</span>
  </button>
</template>

<style scoped>
.limit {
  --tone: color-mix(in srgb, var(--text-warning) 55%, var(--text-tertiary));
  display: flex;
  flex: none;
  align-items: center;
  gap: 6px;
  height: 28px;
  margin-left: auto;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-tertiary);
  font: inherit;
  font-size: var(--text-small);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.limit:is(:hover, :focus-visible) {
  outline: none;
  background: var(--bg-hover);
}

.almost {
  --tone: color-mix(in srgb, var(--text-danger) 60%, var(--text-tertiary));
}

.ring {
  fill: none;
  stroke-width: 2;
}

.track {
  stroke: color-mix(in srgb, var(--tone) 28%, transparent);
}

/* Starts at the top. */
.fill {
  stroke: var(--tone);
  stroke-linecap: round;
  transform: rotate(-90deg);
  transform-origin: center;
}

.left {
  color: var(--tone);
  font-weight: 500;
}

.reset {
  display: flex;
  align-items: center;
  gap: 4px;
}
</style>
