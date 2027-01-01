<script setup lang="ts">
import { computed } from "vue";
import Button from "../../ui/Button.vue";
import { wishOf, type Approval, type Choice } from "./conversation";
import CodeBlock from "../../ui/markdown/CodeBlock.vue";

const { agent, approval } = defineProps<{
  agent: string;
  approval: Approval;
}>();
const emit = defineEmits<{ answer: [choice: Choice] }>();

const title = computed(() => `${agent} ${wishOf(approval)}`);
</script>

<template>
  <section class="approval" role="group" :aria-label="`${title} ${approval.target}`">
    <p class="title" role="status">{{ title }}</p>
    <pre class="target">{{ approval.target }}</pre>
    <CodeBlock v-if="approval.output" class="preview" :code="approval.output" :language="approval.language" />
    <div v-if="approval.options" class="choices">
      <Button v-for="{ id, name } in approval.options" :key="id" @click="emit('answer', { option: id })">
        {{ name }}
      </Button>
    </div>
    <div v-else class="choices">
      <Button class="deny" @click="emit('answer', 'deny')">Deny</Button>
      <Button v-if="approval.always" @click="emit('answer', 'always')">{{ approval.always }}</Button>
      <Button variant="primary" @click="emit('answer', 'once')">Allow</Button>
    </div>
  </section>
</template>

<style scoped>
.approval {
  display: grid;
  gap: var(--space-3);
  padding: var(--space-4);
  border-radius: var(--radius-large);
  background: var(--bg-root);
  font-size: var(--text-small);
  animation: come 220ms var(--ease-out);
}

/* It asks for a look, and a jump would be missed or startle. */
@keyframes come {
  from {
    opacity: 0;
    transform: translateY(8px);
  }
}

.approval > * {
  min-width: 0;
}

.title {
  margin: 0;
  font-weight: 600;
}

/* Shows all of it, because the user decides about it. */
.target {
  max-height: 200px;
  margin: 0;
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  overflow-y: auto;
  font: 12px / 1.6 var(--font-mono);
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}

.preview {
  max-height: 280px;
  margin: 0;
  overflow-y: auto;
}

.choices {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: var(--space-2);
}

.deny {
  margin-right: auto;
}
</style>
