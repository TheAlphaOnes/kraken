<script setup lang="ts">
import { computed, shallowRef } from "vue";
import { ChevronRight, Lamp } from "reicon-vue";
import { useClock } from "../../lib/clock";
import { formatDuration, secondsOf, type Step, type ToolPart } from "./conversation";
import StepRow from "./StepRow.vue";
import EditStep from "./EditStep.vue";
import ToolStep from "./ToolStep.vue";

const { steps, isRunning } = defineProps<{
  steps: Step[];
  isRunning: boolean;
}>();

/** The steps are made when they are first opened. */
const wasOpened = shallowRef(false);
const now = useClock(() => isRunning);
const duration = computed(() => formatDuration(secondsOf(steps, now.value)));
/** What it wrote stands in the chat, one row per file. The rest is folded. */
const edits = computed(() => {
  const byFile = new Map<string, ToolPart[]>();
  for (const step of steps) {
    if (step.type !== "tool" || step.kind !== "edit") continue;
    byFile.set(step.target, [...(byFile.get(step.target) ?? []), step]);
  }
  return byFile;
});
const others = computed(() => steps.filter((step) => step.type !== "tool" || step.kind !== "edit"));
const hasFailure = computed(() => others.value.some((step) => step.type === "tool" && step.status === "failed"));
</script>

<template>
  <div class="work">
    <details v-if="others.length > 0" class="others">
      <summary class="summary" @click="wasOpened = true">
        {{ isRunning ? "Working" : "Worked" }} for {{ duration }}
        <span v-if="hasFailure && !isRunning" class="failure">A step failed</span>
        <ChevronRight class="chevron" :size="14" aria-hidden="true" />
      </summary>
      <div v-if="wasOpened" class="steps">
        <template v-for="(step, i) in others" :key="i">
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
    <EditStep v-for="[file, tools] in edits" :key="file" :file="file" :edits="tools" />
  </div>
</template>

<style scoped>
.work {
  border-bottom: 1px solid var(--border-default);
  color: var(--text-secondary);
}

.others:not(:last-child) > .summary {
  padding-bottom: var(--space-1);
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

.others[open] > .summary > .chevron {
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
