<script setup lang="ts">
import { computed } from "vue";
import { FileText, Magnifier, MessageQuestion, Pen, TerminalSquare, type IconComponent } from "reicon-vue";
import { TOOL_LABELS, type ToolPart } from "./conversation";
import CodeBlock from "../../ui/markdown/CodeBlock.vue";
import StepRow from "./StepRow.vue";

const { tool } = defineProps<{ tool: ToolPart }>();

const ICONS: Record<ToolPart["kind"], IconComponent> = {
  read: FileText,
  edit: Pen,
  search: Magnifier,
  run: TerminalSquare,
  ask: MessageQuestion,
};

const labels = computed(() => TOOL_LABELS[tool.kind]);
</script>

<template>
  <StepRow
    :icon="ICONS[tool.kind]"
    :is-running="tool.status === 'running'"
    :has-failed="tool.status === 'failed'"
    :has-details="Boolean(tool.output)"
  >
    <template #label>
      {{ tool.status === "running" ? labels.running : labels.done }}
      <code class="target">{{ tool.target }}</code>
      <span v-if="tool.status === 'failed'" class="failure"> Failed</span>
    </template>
    <CodeBlock v-if="tool.output" :code="tool.output" :language="tool.language" />
  </StepRow>
</template>

<style scoped>
.target {
  color: var(--text-primary);
  font: 12px var(--font-mono);
}

.failure {
  color: var(--text-danger);
}
</style>
