<script setup lang="ts">
import { computed } from "vue";
import { Pen } from "reicon-vue";
import CodeBlock from "../../ui/markdown/CodeBlock.vue";
import LineCount from "../changes/LineCount.vue";
import { countLines, fileOf, TOOL_LABELS, type ToolPart } from "./conversation";
import OpenFile from "./OpenFile.vue";
import StepRow from "./StepRow.vue";

/** All edits of one file in a row, with their diffs. */
const { edits } = defineProps<{ file: string; edits: ToolPart[] }>();

const isRunning = computed(() => edits.some(({ status }) => status === "running"));
const hasFailed = computed(() => edits.every(({ status }) => status === "failed"));
const shown = computed(() => edits.filter(({ output }) => output));
const written = computed(() => edits.map(fileOf).find(Boolean) ?? null);
const lines = computed(() => {
  const diffs = edits.filter(({ status, language }) => status === "done" && language === "diff");
  return countLines(diffs.map(({ output }) => output).join("\n"));
});
</script>

<template>
  <StepRow :icon="Pen" :is-running="isRunning" :has-failed="hasFailed" :has-details="shown.length > 0">
    <template #label>
      <span class="label">
        {{ isRunning ? TOOL_LABELS.edit.running : TOOL_LABELS.edit.done }}
        <code class="file" :title="file">{{ file }}</code>
        <LineCount :change="lines" />
        <span v-if="hasFailed" class="failure">Failed</span>
      </span>
    </template>
    <template #action><OpenFile :file="written" /></template>
    <div class="diffs">
      <CodeBlock v-for="edit in shown" :key="edit.id" :code="edit.output!" :language="edit.language" />
    </div>
  </StepRow>
</template>

<style scoped>
.label {
  display: flex;
  align-items: center;
  gap: 6px;
}

/* The numbers stay when the name is long. */
.file {
  overflow: hidden;
  color: var(--text-primary);
  font: 12px var(--font-mono);
  text-overflow: ellipsis;
}

.failure {
  color: var(--text-danger);
}

.diffs {
  display: grid;
  gap: var(--space-1);
}

.diffs > * {
  min-width: 0;
}
</style>
