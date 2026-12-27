<script setup lang="ts">
import { nextTick } from "vue";
import { ArrowUp, ChevronUp, Edit, UserAdd, X } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import { messageText, type UserMessage } from "./conversation";

/** What the user sent while the agent worked. It looks as it will in the chat, only fainter. */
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

/** When it goes out. Said once for all that follow with the same answer. */
function stateOf(i: number): string {
  const isSame = i > 0 && isGiven(messages[i]) === isGiven(messages[i - 1]);
  if (isSame) return "";
  if (isGiven(messages[i])) return "Read after this step";
  return isWorking ? "Sent after this reply" : "Not sent";
}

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
      <span class="state" role="status">{{ stateOf(i) }}</span>
      <div class="actions">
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
        <template v-if="canTakeBack || !isGiven(message)">
          <IconButton small :icon="Edit" label="Edit" @click="emit('edit', message)" />
          <IconButton small :icon="X" label="Do not send" @click="emit('remove', message.id)" />
        </template>
      </div>
      <span class="text" :title="nameOf(message)">{{ nameOf(message) }}</span>
    </li>
  </ol>
</template>

<style scoped>
/* In line with the messages of the chat, which are not as wide as the message box. */
.waiting {
  display: grid;
  gap: var(--space-1);
  max-height: 140px;
  margin: 0 max(-1 * var(--space-3), (100% - var(--composer-width)) / 2);
  padding: var(--space-1) var(--space-4) var(--space-2);
  overflow-y: auto;
  list-style: none;
}

/* What can be done with it takes the place of its state. */
.message {
  display: grid;
  grid-template-columns: minmax(max-content, 1fr) auto;
  align-items: center;
  gap: var(--space-2);
}

.state,
.actions {
  grid-area: 1 / 1;
  justify-self: end;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.state {
  color: var(--text-tertiary);
  font-size: 12px;
}

.actions {
  display: flex;
  opacity: 0;
}

.message:is(:hover, :focus-within) > .actions {
  opacity: 1;
}

.message:is(:hover, :focus-within) > .state {
  opacity: 0;
}

.text {
  grid-area: 1 / 2;
  min-width: 0;
  padding: 6px var(--space-3);
  border-radius: 16px;
  background: var(--bg-hover);
  color: var(--text-secondary);
  line-height: 20px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
