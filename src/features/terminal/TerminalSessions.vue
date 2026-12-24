<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed } from "vue";
import { isMac, shortcutLabel } from "../../lib/platform";
import SessionList from "../../ui/SessionList.vue";
import { useChatsStore } from "../chat/chats-store";
import { OUTCOMES, taskKey } from "./task";
import TaskList from "./TaskList.vue";
import { titleOf, useTerminalsStore } from "./terminals-store";

const terminals = useTerminalsStore();
const { tabs, activeId, shownTask } = storeToRefs(terminals);
const { open, activate, requestClose, showTask } = terminals;
const chats = useChatsStore();

const items = computed(() =>
  tabs.value.map((tab) => ({
    id: String(tab.id),
    title: titleOf(tab),
    detail: tab.failed ? "Failed" : tab.wantsAttention ? "Waiting" : undefined,
  })),
);

const taskItems = computed(() => {
  const chat = chats.active;
  if (!chat) return [];
  const subagents = chats.subagentsOf(chat);
  return chat.tasks.map((task) => ({
    key: taskKey(task),
    title: task.title,
    detail: OUTCOMES[task.status],
    agent: subagents.find((subagent) => subagent.id === task.subagent)?.provider ?? chat.setup.agent,
  }));
});
</script>

<template>
  <div class="sidebar">
    <div class="terminals">
      <SessionList
        title="Terminals"
        create-label="New terminal"
        remove-label="Close"
        :shortcut="shortcutLabel('T', { shift: !isMac })"
        :items="items"
        :active-id="activeId === null ? null : String(activeId)"
        @create="open"
        @select="activate(Number($event))"
        @remove="requestClose(Number($event))"
      />
    </div>
    <TaskList v-if="taskItems.length > 0" :items="taskItems" :active-key="shownTask" @select="showTask" />
  </div>
</template>

<style scoped>
.sidebar {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.terminals {
  flex: 1;
  min-height: 0;
}
</style>
