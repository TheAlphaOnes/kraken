<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed } from "vue";
import { isMac, shortcutLabel } from "../../lib/platform";
import SessionList from "../../ui/SessionList.vue";
import TaskList from "./TaskList.vue";
import { useTaskTerminalsStore } from "./task-terminals-store";
import { titleOf, useTerminalsStore } from "./terminals-store";

/** The user wants to see a terminal, and not only the list. */
const emit = defineEmits<{ open: [] }>();

const terminals = useTerminalsStore();
const tasks = useTaskTerminalsStore();
const { tabs, activeId, shownTask } = storeToRefs(terminals);
const { open, activate, requestClose } = terminals;

const items = computed(() =>
  tabs.value.map((tab) => ({
    id: String(tab.id),
    title: titleOf(tab),
    detail: tab.failed ? "Failed" : tab.wantsAttention ? "Waiting" : undefined,
  })),
);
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
        :active-id="activeId === null || tasks.shownId ? null : String(activeId)"
        @create="(open(), emit('open'))"
        @select="(activate(Number($event)), emit('open'))"
        @remove="requestClose(Number($event))"
      />
    </div>
    <TaskList :active-key="shownTask" @open="emit('open')" />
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
