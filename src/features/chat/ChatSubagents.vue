<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { StopCircle } from "reicon-vue";
import { formatDuration } from "../../lib/age";
import { useClock } from "../../lib/clock";
import IconButton from "../../ui/IconButton.vue";
import SessionList from "../../ui/SessionList.vue";
import AgentLogo from "./AgentLogo.vue";
import BrailleLoader from "./BrailleLoader.vue";
import { useChatsStore, type Chat } from "./chats-store";
import { secondsOf } from "./conversation";
import SubagentView from "./SubagentView.vue";

/** The subagents of the open chat in the right sidebar, so that the chat stays in view beside their work. */
const { chat } = defineProps<{ chat: Chat | null }>();

const chats = useChatsStore();
const shownId = shallowRef<string | null>(null);
watch(
  () => chat?.id,
  () => (shownId.value = null),
);

/** The last one first. */
const subagents = computed(() => (chat ? chats.subagentsOf(chat).slice().reverse() : []));
const byId = computed(() => new Map(subagents.value.map((subagent) => [subagent.id, subagent])));
const turns = computed(() => (chat && shownId.value ? chats.threadOf(chat, shownId.value) : []));
const items = computed(() => subagents.value.map(({ id, task }) => ({ id, title: task })));
const now = useClock(() => subagents.value.some(({ status }) => status === "running"));
</script>

<template>
  <SubagentView
    v-if="chat && turns.length > 0"
    :key="turns[0].id"
    class="beside"
    data-beside="opened"
    :chat="chat"
    :turns="turns"
    @close="shownId = null"
  />
  <SessionList
    v-else
    title="Subagents"
    :items="items"
    :active-id="null"
    empty-text="The subagents of this chat are listed here."
    @select="shownId = $event"
  >
    <template #icon="{ item }">
      <AgentLogo class="logo" :agent="byId.get(item.id)?.provider ?? chat?.setup.agent ?? ''" :size="14" />
    </template>
    <template #detail="{ item }">
      <BrailleLoader v-if="byId.get(item.id)?.status === 'running'" rhythm="swim" />
      <span class="state" :class="byId.get(item.id)?.status">{{
        byId.get(item.id)?.status === "failed" ? "Failed" : formatDuration(secondsOf([byId.get(item.id)!], now))
      }}</span>
    </template>
    <template #actions="{ item }">
      <IconButton
        v-if="chat && byId.get(item.id)?.status === 'running'"
        small
        :icon="StopCircle"
        :label="`Stop “${item.title}”`"
        @click="chats.stopSubagent(chat.id, item.id)"
      />
    </template>
  </SessionList>
</template>

<style scoped>
/* The bottom bar is not here. */
.beside {
  --bottom-bar-clearance: calc(var(--space-2) + var(--space-1));
}

.logo {
  flex: none;
}

.state {
  flex: none;
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.state.failed {
  color: var(--text-danger);
}
</style>
