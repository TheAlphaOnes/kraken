<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed } from "vue";
import { isMac, shortcutLabel } from "../../lib/platform";
import SessionList from "../../ui/SessionList.vue";
import { titleOf, useTerminalsStore } from "./terminals-store";

const terminals = useTerminalsStore();
const { tabs, activeId } = storeToRefs(terminals);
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
</template>
