<script setup lang="ts">
import { computed } from "vue";
import { NEARLY_USED, resetText } from "./agents/limits-store";
import type { LimitWindow } from "./conversation";

const { window } = defineProps<{ window: LimitWindow }>();

const isNearlyUsed = computed(() => window.isReached || window.used >= NEARLY_USED);
const state = computed(() => (window.isReached ? "Reached" : `${Math.floor(window.used)}% used`));
</script>

<template>
  <div class="limit" :class="{ 'nearly-used': isNearlyUsed }">
    <span class="name">{{ window.name }}</span>
    <span class="state">{{ state }}</span>
    <span class="track" aria-hidden="true">
      <span class="fill" data-progress :style="{ width: `${Math.min(100, window.used)}%` }" />
    </span>
    <span v-if="window.resetsAt" class="reset">{{ resetText(window) }}</span>
  </div>
</template>

<style scoped>
.limit {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 6px var(--space-3);
  font-size: var(--text-small);
  line-height: 18px;
}

.state {
  color: var(--text-secondary);
  font-variant-numeric: tabular-nums;
}

.nearly-used .state {
  color: var(--text-danger);
}

.track {
  grid-column: 1 / -1;
  height: 4px;
  border-radius: 2px;
  background: var(--bg-selected);
  overflow: hidden;
}

.fill {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
  transition: width 280ms var(--ease-out);
}

.nearly-used .fill {
  background: var(--text-danger);
}

.reset {
  grid-column: 1 / -1;
  color: var(--text-tertiary);
  font-size: 12px;
}
</style>
