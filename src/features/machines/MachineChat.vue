<script setup lang="ts">
import AgentLogo from "../chat/AgentLogo.vue";
import type { Chat } from "../chat/chats-store";
import { baseName } from "../project/project-store";

/** A chat on the map of the machines. It can be carried, and a click has the same in a menu. */
const { chat, canMove, isMoving, isCarried } = defineProps<{
  chat: Chat;
  canMove: boolean;
  isMoving: boolean;
  isCarried: boolean;
}>();
const emit = defineEmits<{ press: [event: PointerEvent]; choose: [element: HTMLElement] }>();
</script>

<template>
  <button
    type="button"
    class="chat"
    :class="{ carried: isCarried, still: !canMove }"
    :data-chat="chat.id"
    aria-haspopup="menu"
    :aria-disabled="!canMove"
    :title="`${chat.title}\n${baseName(chat.project)}${canMove || isMoving ? '' : '\nIt can move when its agent is done.'}`"
    @pointerdown="canMove && emit('press', $event)"
    @click="canMove && emit('choose', $event.currentTarget as HTMLElement)"
  >
    <AgentLogo :agent="chat.setup.agent" :size="14" />
    <span class="title">{{ chat.title }}</span>
    <span v-if="isMoving" class="state" data-progress>Moving…</span>
    <span v-else-if="chat.isWorking" class="state working" data-progress>Works</span>
  </button>
</template>

<style scoped>
.chat {
  position: relative;
  display: flex;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
  min-width: 0;
  height: 30px;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
  font-size: 12px;
  text-align: left;
  cursor: grab;
  touch-action: none;
  user-select: none;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.chat:hover {
  background: var(--bg-selected);
}

.still {
  cursor: default;
}

.still:hover {
  background: var(--bg-hover);
}

.chat.carried {
  z-index: 2;
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  cursor: grabbing;
}

.title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.state {
  flex: none;
  color: var(--text-tertiary);
  animation: breathe 1.6s ease-in-out infinite;
}

.working {
  color: var(--text-running);
}

@keyframes breathe {
  50% {
    opacity: 0.45;
  }
}
</style>
