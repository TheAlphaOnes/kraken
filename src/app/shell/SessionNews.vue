<script setup lang="ts">
import { computed } from "vue";
import AgentLogo from "../../features/chat/AgentLogo.vue";
import { useChatsStore, type Chat } from "../../features/chat/chats-store";

/** Which chats want the user, for when the list of the left sidebar cannot say it. */
const { inCenter } = defineProps<{
  /** The chat that the user already has in front. */
  inCenter?: string;
}>();
const emit = defineEmits<{ open: [id: string] }>();

const chats = useChatsStore();

/** The most urgent comes first. An agent that waits does nothing until then. */
const STATES = ["Needs you", "Could not finish", "Done"] as const;
type State = (typeof STATES)[number];

function stateOf(chat: Chat): State | undefined {
  if (chats.isWaiting(chat)) return "Needs you";
  return chat.unseen && (chat.unseen === "failed" ? "Could not finish" : "Done");
}

const news = computed(() =>
  chats
    .allChats()
    .filter(({ id }) => id !== inCenter && !chats.seenIds.includes(id))
    .flatMap((chat) => {
      const state = stateOf(chat);
      return state ? { chat, state } : [];
    })
    .sort((a, b) => STATES.indexOf(a.state) - STATES.indexOf(b.state)),
);
const first = computed(() => news.value[0]);
const all = computed(() => news.value.map(({ chat, state }) => `${chat.title}: ${state.toLowerCase()}`).join("\n"));
</script>

<template>
  <!-- It is always there, so that a screen reader tells what comes into it. -->
  <div class="news" role="status">
    <Transition name="news">
      <button v-if="first" type="button" class="open" :title="all" @click="emit('open', first.chat.id)">
        <AgentLogo class="logo" :agent="first.chat.setup.agent" :size="14" />
        <span class="title">{{ first.chat.title }}</span>
        <span class="state" :class="{ waits: first.state === 'Needs you', failed: first.state === 'Could not finish' }">
          {{ first.state }}
        </span>
        <span v-if="news.length > 1" class="more" :aria-label="`and ${news.length - 1} more`">
          +{{ news.length - 1 }}
        </span>
      </button>
    </Transition>
  </div>
</template>

<style scoped>
.news {
  display: flex;
  flex: 0 1 auto;
  min-width: 0;
}

.news:empty {
  display: none;
}

.open {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  max-width: 280px;
  height: 28px;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  color: var(--text-secondary);
  font: inherit;
  font-size: var(--text-small);
  white-space: nowrap;
  transition:
    background-color var(--duration-fast) var(--ease-out),
    color var(--duration-fast) var(--ease-out);
}

.open:is(:hover, :focus-visible) {
  outline: none;
  background: var(--bg-selected);
  color: var(--text-primary);
}

.logo,
.state,
.more {
  flex: none;
}

.title {
  overflow: hidden;
  text-overflow: ellipsis;
}

.state {
  color: var(--text-success);
}

.waits {
  color: var(--accent-text);
}

.failed {
  color: var(--text-danger);
}

.more {
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
}

.news-enter-active,
.news-leave-active {
  transition:
    opacity var(--duration-fast) var(--ease-out),
    transform var(--duration-fast) var(--ease-out);
}

.news-enter-from,
.news-leave-to {
  opacity: 0;
  transform: translateX(-6px);
}

@container center (max-width: 456px) {
  .title {
    display: none;
  }
}
</style>
