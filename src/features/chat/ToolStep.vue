<script setup lang="ts">
import { computed, shallowRef, useTemplateRef, watch } from "vue";
import { FileText, Magnifier, MessageQuestion, Pen, TerminalSquare, type IconComponent } from "reicon-vue";
import { fileOf, TOOL_LABELS, type ToolPart } from "./conversation";
import CodeBlock from "../../ui/markdown/CodeBlock.vue";
import OpenFile from "./OpenFile.vue";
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

const target = useTemplateRef<HTMLElement>("target");
/** The row was too narrow for the command. It stays true, so that an open row does not close by itself. */
const isCut = shallowRef(false);
watch([target, isCut], ([element, isCut], _, onCleanup) => {
  const label = element?.parentElement;
  if (!label || isCut || tool.kind !== "run") return;
  const observer = new ResizeObserver(() => noteCut(label));
  observer.observe(label);
  onCleanup(() => observer.disconnect());
});
function noteCut({ scrollWidth, clientWidth }: HTMLElement) {
  if (scrollWidth > clientWidth) isCut.value = true;
}
/** The whole command, when the row does not show it. */
const command = computed(() =>
  tool.kind === "run" && (isCut.value || tool.target.includes("\n")) ? tool.target : null,
);
</script>

<template>
  <StepRow
    :icon="ICONS[tool.kind]"
    :is-running="tool.status === 'running'"
    :has-failed="tool.status === 'failed'"
    :has-details="Boolean(command || tool.output || tool.isOutputRemoved)"
  >
    <template #label>
      {{ tool.status === "running" ? labels.running : labels.done }}
      <code ref="target" class="target">{{ tool.target }}</code>
      <span v-if="tool.status === 'failed'" class="failure"> Failed</span>
    </template>
    <template #action><OpenFile :file="fileOf(tool)" /></template>
    <div class="blocks">
      <CodeBlock v-if="command" :code="command" language="bash" />
      <CodeBlock v-if="tool.output" :code="tool.output" :language="tool.language" />
      <p v-else-if="tool.isOutputRemoved" class="removed">Output removed to save space</p>
    </div>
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

.removed {
  margin: 0;
  color: var(--text-tertiary);
}

.blocks {
  display: grid;
  gap: var(--space-1);
}

.blocks > * {
  min-width: 0;
}
</style>
