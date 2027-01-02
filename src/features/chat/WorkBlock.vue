<script setup lang="ts">
import { computed, shallowRef } from "vue";
import { formatDuration } from "../../lib/age";
import { ChevronRight, Bulb2 } from "reicon-vue";
import { useClock } from "../../lib/clock";
import { lastLine, secondsOf, settled, workLabel, type Step, type ToolPart } from "./conversation";
import StepRow from "./StepRow.vue";
import EditStep from "./EditStep.vue";
import ToolStep from "./ToolStep.vue";

const { steps, isRunning } = defineProps<{
  steps: Step[];
  isRunning: boolean;
}>();

const isEdit = (step: Step) => step.type === "tool" && step.kind === "edit";
const hasFailed = (step: Step) => step.type === "tool" && step.status === "failed";

/** The steps are made when they are first opened. */
const wasOpened = shallowRef(false);
const now = useClock(() => isRunning);
const duration = computed(() => formatDuration(secondsOf(steps, now.value)));
/** What it wrote stands in the chat, one row per file. The rest is folded. */
const edits = computed(() => {
  const byFile = new Map<string, ToolPart[]>();
  for (const step of steps) {
    if (step.type !== "tool" || !isEdit(settled(step))) continue;
    const { target } = settled(step);
    byFile.set(target, [...(byFile.get(target) ?? []), step]);
  }
  return byFile;
});
const others = computed(() => steps.filter((step) => !isEdit(settled(step))));
const failures = computed(() => others.value.map(settled).filter(hasFailed).length);
</script>

<template>
  <div class="work">
    <details v-if="others.length > 0" class="others">
      <summary class="summary" @click="wasOpened = true">
        <span class="label">{{ workLabel(steps, isRunning) }}</span>
        <span class="duration">· {{ duration }}</span>
        <span v-if="failures > 0" class="failure">
          {{ failures === 1 ? "1 step failed" : `${failures} steps failed` }}
        </span>
        <ChevronRight class="chevron" :size="14" aria-hidden="true" />
      </summary>
      <div v-if="wasOpened" class="steps">
        <template v-for="(step, i) in others" :key="i">
          <ToolStep v-if="step.type === 'tool'" :tool="step" />
          <StepRow v-else :icon="Bulb2" :is-running="!step.endedAt" :has-details="Boolean(step.text)">
            <template #label>
              <template v-if="step.endedAt">Thought for {{ formatDuration(secondsOf([step], now)) }}</template>
              <template v-else>
                Thinking <span class="thought">{{ lastLine(step.text) }}</span>
              </template>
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

.label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.duration,
.failure {
  flex: none;
}

/* One phrase with the label. */
.duration {
  margin-left: calc(-1 * var(--space-1));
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

/* From the icon of a step to the next one, so that they read as one way. */
.steps > :deep(.step) {
  position: relative;
}

.steps > :deep(.step:not(:last-child))::before {
  content: "";
  position: absolute;
  top: 25px;
  bottom: -3px;
  left: 7.5px;
  width: 1px;
  background: var(--border-strong);
}

.thought {
  color: var(--text-tertiary);
}

.thinking {
  margin: 0;
  line-height: 1.6;
  white-space: pre-wrap;
}
</style>
