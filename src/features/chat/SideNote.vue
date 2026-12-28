<script setup lang="ts">
/** In the line above the message box of a side chat: that it goes, and the way to keep it. */
const emit = defineEmits<{ keep: [] }>();
</script>

<template>
  <span class="note">
    Goes when you close it
    <button type="button" class="keep" title="Puts it in the list of your chats" @click="emit('keep')">Keep it</button>
  </span>
</template>

<style scoped>
.note {
  display: flex;
  align-items: center;
  gap: var(--space-1);
  padding-left: var(--space-2);
  color: var(--text-tertiary);
  font-size: 12px;
  white-space: nowrap;
}

.keep {
  padding: var(--space-1) var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-primary);
  font: inherit;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.keep:hover {
  background: var(--bg-hover);
}
</style>
