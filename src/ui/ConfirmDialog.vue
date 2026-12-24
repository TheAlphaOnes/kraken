<script setup lang="ts">
import { onBeforeUnmount, onMounted, useId, useTemplateRef } from "vue";
import Button from "./Button.vue";

/** Mount it to ask. It opens at once, and the parent removes it on an answer. */
const {
  title,
  confirmLabel,
  cancelLabel = "Cancel",
  isDanger = false,
} = defineProps<{
  title: string;
  confirmLabel: string;
  cancelLabel?: string;
  /** It removes something. */
  isDanger?: boolean;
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
      <div class="words">
        <h2 :id="titleId" class="title">{{ title }}</h2>
        <div class="body"><slot /></div>
      </div>
      <div class="actions">
        <Button class="answer" @click="emit('cancel')">{{ cancelLabel }}<kbd>esc</kbd></Button>
        <Button class="answer" :variant="isDanger ? 'danger' : 'primary'" autofocus @click="emit('confirm')">
          {{ confirmLabel }}<kbd class="enter">↵</kbd>
        </Button>
      </div>
    </dialog>
  </Teleport>
</template>

<style scoped>
.dialog {
  width: min(420px, calc(100vw - 2 * var(--space-6)));
  /* WebKit stretches a modal to the window height without this. */
  height: max-content;
  max-height: calc(100vh - 2 * var(--space-6));
  padding: 0;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-large);
  background: var(--bg-panel);
  color: var(--text-primary);
  /* The same faint light along the top edge as a menu. */
  box-shadow:
    inset 0 1px 0 rgba(255, 255, 255, 0.04),
    var(--shadow-overlay);
}

.dialog::backdrop {
  background: var(--bg-scrim);
}

.dialog[open] {
  animation: appear var(--duration-fast) var(--ease-out);
}

.dialog[open]::backdrop {
  animation: fade var(--duration-fast) var(--ease-out);
}

.words {
  display: grid;
  gap: var(--space-2);
  min-width: 0;
  padding: 20px 20px var(--space-6);
}

.title {
  margin: 0;
  font-size: var(--text-heading);
  font-weight: 600;
  line-height: 1.3;
  letter-spacing: -0.01em;
  text-wrap: balance;
}

.body {
  min-width: 0;
  color: var(--text-secondary);
  font-size: var(--text-small);
  line-height: 1.55;
  overflow-wrap: anywhere;
  text-wrap: pretty;
}

/* What it is about, such as the name of a file. */
.body :slotted(strong) {
  color: var(--text-primary);
  font-weight: 500;
}

/* The answers stand on their own ground, apart from the question. */
.actions {
  display: flex;
  justify-content: flex-end;
  gap: var(--space-2);
  padding: var(--space-3) var(--space-3) var(--space-3) 20px;
  border-top: 1px solid var(--border-default);
  background: var(--bg-raised);
}

/* It has the focus from the start, so a loud ring would only say what Enter does. */
.answer:focus-visible {
  outline: 1px solid var(--border-strong);
  outline-offset: 2px;
}

kbd {
  color: inherit;
  font: inherit;
  font-size: 12px;
  opacity: 0.55;
}

/* Enter presses the button that has the focus. */
.answer:not(:focus) .enter {
  visibility: hidden;
}

@keyframes appear {
  from {
    opacity: 0;
    transform: translateY(4px) scale(0.985);
  }
}

@keyframes fade {
  from {
    opacity: 0;
  }
}
</style>
