<script setup lang="ts">
import { ArrowUp, Clock, Edit, X } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import { messageText, type UserMessage } from "./conversation";

/** What the user sent while the agent worked, on top of the message box. */
const { messages, isWorking } = defineProps<{ messages: readonly UserMessage[]; isWorking: boolean }>();
const emit = defineEmits<{ send: [id: string]; edit: [message: UserMessage]; remove: [id: string] }>();

const nameOf = (message: UserMessage) =>
  messageText(message).trim() || message.attachments.map(({ name }) => name).join(", ");
</script>

<template>
  <ol class="waiting" aria-label="Waiting messages">
    <li v-for="message in messages" :key="message.id" class="message">
      <Clock class="icon" :size="14" aria-hidden="true" />
      <span class="text" :title="nameOf(message)">{{ nameOf(message) }}</span>
      <IconButton
        small
        :icon="ArrowUp"
        :label="isWorking ? 'Stop the reply and send now' : 'Send now'"
        @click="emit('send', message.id)"
      />
      <IconButton small :icon="Edit" label="Edit" @click="emit('edit', message)" />
      <IconButton small :icon="X" label="Remove" @click="emit('remove', message.id)" />
    </li>
  </ol>
</template>

<style scoped>
.waiting {
  max-height: 132px;
  margin: 0 0 var(--space-1);
  padding: 0 0 var(--space-1);
  border-bottom: 1px solid var(--border-default);
  overflow-y: auto;
  list-style: none;
}

.message {
  display: flex;
  align-items: center;
  height: 28px;
  padding-left: var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.icon {
  flex: none;
  margin-right: var(--space-2);
  color: var(--text-tertiary);
}

.text {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
