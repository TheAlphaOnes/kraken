<script setup lang="ts">
import { onBeforeUnmount, shallowRef } from "vue";
import { useChatsStore } from "../features/chat/chats-store";
import { usePublishStore } from "../features/git/publish-store";
import { useCloneStore } from "../features/project/clone-store";
import { useTerminalsStore } from "../features/terminal/terminals-store";
import { askBeforeLeaving } from "../lib/leaving";
import ConfirmDialog from "../ui/ConfirmDialog.vue";

/** Asks before the app ends when that would stop something. */
const chats = useChatsStore();
const publish = usePublishStore();
const clones = useCloneStore();
const terminals = useTerminalsStore();

const counted = (count: number, one: string, many: string) => (count === 0 ? [] : [count === 1 ? one : many]);

const stops = shallowRef<string[]>([]);
let answer: ((leaves: boolean) => void) | null = null;

async function ask(): Promise<boolean> {
  const programs = await terminals.countBusy();
  const all = chats.allChats();
  const agents = all.filter(chats.isActive).length;
  const tasks = all.reduce((sum, chat) => sum + chats.runningTasks(chat).length, 0);
  const cloning = clones.clones.filter(({ phase }) => phase === "running").length;
  stops.value = [
    ...counted(agents, "An agent that works", `${agents} agents that work`),
    ...counted(tasks, "A background task", `${tasks} background tasks`),
    ...counted(programs, "A program in a terminal", `Programs in ${programs} terminals`),
    ...counted(cloning, "A clone", `${cloning} clones`),
    ...(publish.isBusy ? ["Work with Git, such as a push"] : []),
  ];
  if (stops.value.length === 0) return true;
  return new Promise((resolve) => (answer = resolve));
}

function reply(leaves: boolean) {
  stops.value = [];
  answer?.(leaves);
  answer = null;
}

onBeforeUnmount(askBeforeLeaving(ask));
</script>

<template>
  <ConfirmDialog
    v-if="stops.length > 0"
    title="Quit while something still runs?"
    confirm-label="Quit"
    is-danger
    @confirm="reply(true)"
    @cancel="reply(false)"
  >
    This ends:
    <ul class="stops">
      <li v-for="text in stops" :key="text">{{ text }}</li>
    </ul>
  </ConfirmDialog>
</template>

<style scoped>
.stops {
  margin: var(--space-1) 0 0;
  padding-left: var(--space-4);
}
</style>
