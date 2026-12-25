<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { Check, ChevronRight, Record, RecordCircle3 } from "reicon-vue";
import type { PlanStep } from "./conversation";

/** The to-do list of the agent: one line, or all steps. */
const { steps, isWorking } = defineProps<{
  steps: PlanStep[];
  /** The reply goes on, and so can the list. */
  isWorking: boolean;
}>();

/** A longer list would push the reply away. */
const MOST_OPEN = 7;

const MARKS = {
  done: { icon: Check, label: "Done" },
  working: { icon: RecordCircle3, label: "In progress" },
  pending: { icon: Record, label: "To do" },
};

const shown = computed(() =>
  // Nothing is in progress after the end, whatever the agent said last.
  steps.map(({ text, status }) => ({ text, status: status === "working" && !isWorking ? "pending" : status })),
);
const done = computed(() => steps.filter(({ status }) => status === "done").length);
const current = computed(
  () => steps.find(({ status }) => status === "working") ?? steps.find(({ status }) => status === "pending"),
);

/** What the user chose, until the reply ends. */
const chosen = shallowRef<boolean | null>(null);
const isOpen = computed(() => chosen.value ?? (isWorking && steps.length <= MOST_OPEN));
watch(
  () => isWorking,
  () => (chosen.value = null),
);
</script>

<template>
  <details class="plan" :open="isOpen">
    <summary class="summary" @click.prevent="chosen = !isOpen">
      <span class="count">{{ done }} of {{ steps.length }} done</span>
      <span v-if="!isOpen && current" class="current">{{ current.text }}</span>
      <ChevronRight class="chevron" :size="14" aria-hidden="true" />
    </summary>
    <ol class="steps">
      <li v-for="(step, i) in shown" :key="i" class="step" :class="step.status">
        <component
          :is="MARKS[step.status].icon"
          class="mark"
          :size="14"
          role="img"
          :aria-label="MARKS[step.status].label"
        />
        <span class="text">{{ step.text }}</span>
      </li>
    </ol>
  </details>
</template>

<style scoped>
.plan {
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.summary {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  width: fit-content;
  max-width: 100%;
  border-radius: var(--radius-small);
  list-style: none;
  transition: color var(--duration-fast) var(--ease-out);
}

.summary::-webkit-details-marker {
  display: none;
}

.summary:hover {
  color: var(--text-primary);
}

.count {
  flex: none;
  font-variant-numeric: tabular-nums;
}

.current {
  overflow: hidden;
  color: var(--text-tertiary);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.chevron {
  flex: none;
  transition: transform var(--duration-fast) var(--ease-out);
}

.plan[open] > .summary > .chevron {
  transform: rotate(90deg);
}

.steps {
  display: grid;
  gap: var(--space-1);
  margin: var(--space-2) 0 0;
  padding: 0;
  list-style: none;
}

.step {
  display: flex;
  gap: var(--space-2);
  line-height: 1.5;
}

.done {
  color: var(--text-tertiary);
}

.working {
  color: var(--text-primary);
}

/* In the middle of the first line. */
.mark {
  flex: none;
  margin-top: calc((1.5em - 14px) / 2);
}

.text {
  min-width: 0;
  overflow-wrap: anywhere;
}
</style>
