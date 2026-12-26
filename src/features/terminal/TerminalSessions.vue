<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed } from "vue";
import { isMac, shortcutLabel } from "../../lib/platform";
import { SidebarRight } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import SessionList from "../../ui/SessionList.vue";
import TaskList from "./TaskList.vue";
import { useTaskTerminalsStore } from "./task-terminals-store";
import { titleOf, useTerminalsStore } from "./terminals-store";

const terminals = useTerminalsStore();
const tasks = useTaskTerminalsStore();
const { inCenter, activeId, shownTask } = storeToRefs(terminals);
const { open, rename, activate, setAside, requestClose } = terminals;

const items = computed(() =>
  inCenter.value.map((tab) => ({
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
        renames
        can-clear-name
        :shortcut="shortcutLabel('T', { shift: !isMac })"
        :items="items"
        :active-id="activeId === null || tasks.shownId ? null : String(activeId)"
        @create="open()"
        @select="activate(Number($event))"
        @rename="(id, name) => rename(Number(id), name)"
        @remove="requestClose(Number($event))"
      >
        <template #actions="{ item }">
          <IconButton small :icon="SidebarRight" label="Move to the sidebar" @click="setAside(Number(item.id))" />
        </template>
      </SessionList>
    </div>
    <TaskList :active-key="shownTask" />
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
