<script setup lang="ts">
import { X } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import type { Comment } from "./changes-store";

const { comment } = defineProps<{ comment: Comment; label?: string }>();
const emit = defineEmits<{ edit: []; remove: [] }>();
</script>

<template>
  <div class="saved">
    <span class="words">
      <span v-if="label" class="label">{{ label }}</span>
      <button type="button" class="text" title="Edit the comment" @click="emit('edit')">{{ comment.text }}</button>
    </span>
    <IconButton small :icon="X" label="Remove the comment" @click="emit('remove')" />
  </div>
</template>

<style scoped>
.saved {
  display: flex;
  align-items: start;
  gap: var(--space-2);
  padding: var(--space-1) var(--space-1) var(--space-1) var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-raised);
  font: 13px/20px var(--font-ui);
}

.words {
  display: grid;
  flex: 1;
  min-width: 0;
  padding-block: var(--space-1);
}

.label {
  color: var(--text-tertiary);
  font-size: 12px;
}

.text {
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-primary);
  font: inherit;
  text-align: left;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
