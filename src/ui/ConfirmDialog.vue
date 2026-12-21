<script setup lang="ts">
import { onBeforeUnmount, onMounted, useId, useTemplateRef } from "vue";
import Button from "./Button.vue";

/** Mount it to ask. It opens at once, and the parent removes it on an answer. */
const { title, confirmLabel, cancelLabel = "Cancel" } = defineProps<{
  title: string;
  confirmLabel: string;
  cancelLabel?: string;
}>();

const emit = defineEmits<{ confirm: []; cancel: [] }>();

const dialog = useTemplateRef<HTMLDialogElement>("dialog");
const titleId = useId();

// The native modal traps focus, makes the page inert and closes on Escape.
onMounted(() => dialog.value?.showModal());
// Closing it gives the focus back. Removing it does not.
onBeforeUnmount(() => dialog.value?.close());
</script>

<template>
  <Teleport to="body">
    <dialog ref="dialog" class="dialog" :aria-labelledby="titleId" @cancel.prevent="emit('cancel')">
      <div class="content">
        <h2 :id="titleId" class="title">{{ title }}</h2>
        <div class="body"><slot /></div>
        <div class="actions">
          <Button @click="emit('cancel')">{{ cancelLabel }}</Button>
          <Button variant="primary" autofocus @click="emit('confirm')">{{ confirmLabel }}</Button>
        </div>
      </div>
    </dialog>
  </Teleport>
</template>

<style scoped>
.dialog {
  width: min(440px, calc(100vw - 2 * var(--space-6)));
  /* WebKit stretches a modal to the window height without this. */
  height: max-content;
  max-height: calc(100vh - 2 * var(--space-6));
  padding: var(--space-6);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-large);
  background: var(--bg-raised);
  color: var(--text-primary);
  box-shadow: var(--shadow-overlay);
}

.dialog::backdrop {
  background: var(--bg-scrim);
}

.content {
  display: grid;
  gap: var(--space-4);
}

.dialog[open] {
  animation: appear var(--duration-fast) var(--ease-out);
}

.title {
  margin: 0;
  font-size: var(--text-body);
  font-weight: 600;
}

.body {
  min-width: 0;
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.actions {
  display: flex;
  justify-content: flex-end;
  gap: var(--space-2);
}

@keyframes appear {
  from {
    opacity: 0;
    transform: translateY(var(--space-2));
  }
}
</style>
