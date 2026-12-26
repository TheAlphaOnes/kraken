<script setup lang="ts">
import { CheckCircle, Clock, MinusCircle, PauseCircle, XCircle } from "reicon-vue";
import type { RunState } from "../git/github-api";
import { RUN_STATES } from "./runs-store";

/** How a run, a job or a step stands. */
const { state } = defineProps<{ state: RunState }>();

const ICONS = {
  queued: Clock,
  waiting: PauseCircle,
  running: null,
  passed: CheckCircle,
  failed: XCircle,
  cancelled: MinusCircle,
  skipped: MinusCircle,
};
</script>

<template>
  <span class="mark" :class="state" role="img" :aria-label="RUN_STATES[state]" :title="RUN_STATES[state]">
    <component :is="ICONS[state]" v-if="ICONS[state]" :size="16" aria-hidden="true" />
    <span v-else class="dot" data-progress />
  </span>
</template>

<style scoped>
.mark {
  display: grid;
  flex: none;
  place-items: center;
  width: 16px;
  height: 16px;
  color: var(--text-tertiary);
}

.passed {
  color: var(--text-success);
}

.failed {
  color: var(--text-danger);
}

.waiting {
  color: var(--text-warning);
}

.dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--text-warning);
  animation: breathe 1.6s ease-in-out infinite;
}

@keyframes breathe {
  50% {
    opacity: 0.45;
  }
}
</style>
