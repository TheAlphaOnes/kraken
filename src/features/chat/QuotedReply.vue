<script setup lang="ts">
import { Reply as ReplyIcon } from "reicon-vue";
import type { Reply } from "./conversation";

/** The words of an agent that a message answers. */
const { reply } = defineProps<{ reply: Reply }>();
</script>

<template>
  <p class="quoted" :title="reply.text">
    <ReplyIcon class="icon" :size="14" :aria-label="`In reply to ${reply.agent}`" />
    <span class="words">{{ reply.text }}</span>
    <slot />
  </p>
</template>

<style scoped>
.quoted {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  max-width: 100%;
  margin: 0;
  color: var(--text-tertiary);
  font-size: var(--text-small);
}

.icon {
  flex: none;
}

.words {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
