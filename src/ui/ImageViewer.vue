<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef } from "vue";
import { useCover } from "./covers";

/** Mount it to show a picture large. The parent removes it on `close`. */
const { source, name } = defineProps<{ source: string; name: string }>();
const emit = defineEmits<{ close: [] }>();

const dialog = useTemplateRef<HTMLDialogElement>("dialog");
useCover(dialog);

// The native modal makes the page inert and closes on Escape.
onMounted(() => dialog.value?.showModal());
// Closing it gives the focus back. Removing it does not.
onBeforeUnmount(() => dialog.value?.close());
</script>

<template>
  <Teleport to="body">
    <dialog ref="dialog" class="viewer" :aria-label="name" @cancel.prevent="emit('close')" @click="emit('close')">
      <img class="picture" :src="source" :alt="name" draggable="false" />
    </dialog>
  </Teleport>
</template>

<style scoped>
.viewer {
  width: 100vw;
  max-width: none;
  height: 100vh;
  max-height: none;
  padding: var(--space-6);
  border: 0;
  outline: none;
  background: none;
}

.viewer[open] {
  display: grid;
  place-items: center;
  animation: appear var(--duration-fast) var(--ease-out);
}

.viewer::backdrop {
  background: var(--bg-scrim);
}

.picture {
  max-width: calc(100vw - 2 * var(--space-6));
  max-height: calc(100vh - 2 * var(--space-6));
  border-radius: var(--radius-medium);
  box-shadow: var(--shadow-overlay);
}

@keyframes appear {
  from {
    opacity: 0;
    transform: scale(0.98);
  }
}
</style>
