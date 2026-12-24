<script setup lang="ts">
import { computed, shallowRef } from "vue";
import { ChevronRight, Lamp } from "reicon-vue";
import { useClock } from "../../lib/clock";
import { formatDuration, secondsOf, type Step } from "./conversation";
import StepRow from "./StepRow.vue";
import ToolStep from "./ToolStep.vue";

const { steps, isRunning } = defineProps<{
  steps: Step[];
  isRunning: boolean;
}>();

/** The steps are made when they are first opened. */
const wasOpened = shallowRef(false);
const now = useClock(() => isRunning);
const duration = computed(() => formatDuration(secondsOf(steps, now.value)));
const hasFailure = computed(() => steps.some((step) => step.type === "tool" && step.status === "failed"));
</script>

<template>
  <details class="work">
    <summary class="summary" @click="wasOpened = true">
      {{ isRunning ? "Working" : "Worked" }} for {{ duration }}
      <span v-if="hasFailure && !isRunning" class="failure">A step failed</span>
      <ChevronRight class="chevron" :size="14" aria-hidden="true" />
    </summary>
    <div v-if="wasOpened" class="steps">
      <template v-for="(step, i) in steps" :key="i">
        <ToolStep v-if="step.type === 'tool'" :tool="step" />
        <StepRow v-else :icon="Lamp" :is-running="!step.endedAt">
          <template #label>
            {{ step.endedAt ? `Thought for ${formatDuration(secondsOf([step], now))}` : "Thinking" }}
          </template>
          <p class="thinking">{{ step.text }}</p>
        </StepRow>
      </template>
    </div>
  </details>
</template>

<style scoped>
.work {
  border-bottom: 1px solid var(--border-default);
  color: var(--text-secondary);
}

.summary {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  padding-bottom: var(--space-2);
  border-radius: var(--radius-small);
  font-variant-numeric: tabular-nums;
  list-style: none;
  transition: color var(--duration-fast) var(--ease-out);
}

.summary::-webkit-details-marker {
  display: none;
}

.summary:hover {
  color: var(--text-primary);
}

.failure {
  color: var(--text-danger);
  font-size: var(--text-small);
}

.chevron {
  flex: none;
  transition: transform var(--duration-fast) var(--ease-out);
}

.work[open] > .summary > .chevron {
  transform: rotate(90deg);
}

.steps {
  padding-bottom: var(--space-2);
}

.thinking {
  margin: 0;
  line-height: 1.6;
  white-space: pre-wrap;
}
</style>
