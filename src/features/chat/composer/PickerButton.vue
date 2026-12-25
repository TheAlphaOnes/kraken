<script setup lang="ts">
import { ChevronDown } from "reicon-vue";

const { label, isOpen } = defineProps<{ label: string; isOpen: boolean }>();
</script>

<template>
  <button type="button" class="picker-button" :aria-expanded="isOpen" :aria-label="label">
    <slot />
    <ChevronDown class="arrow" :size="12" aria-hidden="true" />
  </button>
</template>

<style scoped>
.picker-button {
  display: flex;
  align-items: center;
  gap: 6px;
  max-width: 100%;
  height: var(--control-size);
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  font-size: var(--text-small);
  font-weight: 500;
  white-space: nowrap;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.picker-button:hover,
.picker-button[aria-expanded="true"] {
  background: var(--bg-hover);
}

.arrow {
  flex: none;
  color: var(--text-tertiary);
}

/* In the sidebar, the names need the room. */
@container center (max-width: 420px) {
  .picker-button {
    padding-inline: var(--space-1);
  }

  .arrow {
    display: none;
  }
}
</style>
