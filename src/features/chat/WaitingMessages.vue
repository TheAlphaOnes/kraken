<script setup lang="ts">
import { nextTick } from "vue";
import { ArrowUp, ChevronUp, Clock, Edit, UserAdd, X } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import { messageText, type UserMessage } from "./conversation";

/** What the user sent while the agent worked, on top of the message box. */
const { messages, steering, isWorking, canTakeBack } = defineProps<{
  messages: readonly UserMessage[];
  /** The ids of those that the agent has and did not read yet. */
  steering: readonly string[];
  isWorking: boolean;
  /** The agent can give back what it did not read yet. */
  canTakeBack: boolean;
}>();
const emit = defineEmits<{
  send: [id: string];
  moveUp: [id: string];
  /** To a subagent. The menu opens at the button. */
  assign: [id: string, button: HTMLElement];
  edit: [message: UserMessage];
  remove: [id: string];
}>();

const isGiven = ({ id }: UserMessage) => steering.includes(id);

/** The row moves in the page, which takes the focus from its button. */
async function moveUp(id: string, event: MouseEvent) {
  const button = event.currentTarget as HTMLElement;
  emit("moveUp", id);
  await nextTick();
  button.focus();
}

const nameOf = (message: UserMessage) =>
  messageText(message).trim() || message.attachments.map(({ name }) => name).join(", ");
</script>

<template>
  <ol class="waiting" aria-label="Waiting messages">
    <li v-for="(message, i) in messages" :key="message.id" class="message">
      <Clock class="icon" :size="14" aria-hidden="true" />
      <span class="text" :title="nameOf(message)">{{ nameOf(message) }}</span>
      <span v-if="isGiven(message)" class="given" role="status">Read after this step</span>
      <IconButton
        v-if="i > 0 && !isGiven(message) && !isGiven(messages[i - 1])"
        small
        :icon="ChevronUp"
        label="Move up"
        @click="moveUp(message.id, $event)"
      />
      <IconButton
        v-if="!message.command && (canTakeBack || !isGiven(message))"
        small
        :icon="UserAdd"
        label="Give to a subagent"
        aria-haspopup="menu"
        @click="emit('assign', message.id, $event.currentTarget as HTMLElement)"
      />
      <IconButton
        small
        :icon="ArrowUp"
        :label="isWorking ? 'Stop the reply and send now' : 'Send now'"
        @click="emit('send', message.id)"
      />
      <template v-if="!isGiven(message)">
        <IconButton small :icon="Edit" label="Edit" @click="emit('edit', message)" />
        <IconButton small :icon="X" label="Remove" @click="emit('remove', message.id)" />
      </template>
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

.given {
  flex: none;
  margin-inline: var(--space-2);
  color: var(--text-tertiary);
}

.text {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
