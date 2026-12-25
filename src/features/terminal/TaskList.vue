<script setup lang="ts">
import { openUrl } from "@tauri-apps/plugin-opener";
import { storeToRefs } from "pinia";
import { shallowRef } from "vue";
import { X } from "reicon-vue";
import { shortAge } from "../../lib/age";
import { useClock } from "../../lib/clock";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import IconButton from "../../ui/IconButton.vue";
import AgentLogo from "../chat/AgentLogo.vue";
import type { BackgroundTask } from "../chat/agents/agent";
import { useTaskTerminalsStore } from "./task-terminals-store";

/** What the agents of the open chat left running, below the terminals of the user. */
const { activeKey } = defineProps<{ activeKey: string | null }>();

const emit = defineEmits<{ open: [] }>();

const OUTCOMES = { running: "", stopping: "Stopping…", ended: "Ended", failed: "Failed", stopped: "Stopped" };

const store = useTaskTerminalsStore();
const { items } = storeToRefs(store);
const now = useClock(() => items.value.some(({ task }) => task.endedAt === undefined));
const problem = shallowRef<string | null>(null);
const pendingStop = shallowRef<BackgroundTask | null>(null);

async function act(work: Promise<unknown>) {
  problem.value = null;
  await work.catch((reason) => (problem.value = String(reason)));
}

function confirmStop() {
  const task = pendingStop.value;
  pendingStop.value = null;
  if (task) void act(task.stop());
}
</script>

<template>
  <section v-if="items.length > 0" class="tasks" aria-label="Background tasks">
    <h2 class="title">Background tasks</h2>
    <ul class="list">
      <li v-for="{ key, task, agent } in items" :key="key" class="item" :class="{ active: key === activeKey }">
        <button
          type="button"
          class="open"
          :title="task.title"
          :aria-current="key === activeKey ? 'true' : undefined"
          @click="(store.show(key), emit('open'))"
        >
          <AgentLogo class="logo" :agent="agent" :size="14" />
          <span class="name">{{ task.title }}</span>
          <span class="state" :class="task.status">
            {{ OUTCOMES[task.status] || shortAge(task.startedAt, now) }}
          </span>
        </button>
        <button
          v-if="task.port && task.endedAt === undefined"
          type="button"
          class="address"
          :title="`Open localhost:${task.port} in the browser`"
          @click="act(openUrl(`http://localhost:${task.port}`))"
        >
          :{{ task.port }}
        </button>
        <span class="actions">
          <IconButton
            v-if="task.status === 'running'"
            small
            :icon="X"
            :label="`Stop ${task.title}`"
            @click="pendingStop = task"
          />
          <IconButton
            v-else-if="task.endedAt !== undefined"
            small
            :icon="X"
            :label="`Close ${task.title}`"
            @click="store.close(key)"
          />
        </span>
      </li>
    </ul>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <ConfirmDialog
      v-if="pendingStop"
      title="Stop this background task?"
      confirm-label="Stop task"
      is-danger
      @confirm="confirmStop"
      @cancel="pendingStop = null"
    >
      <strong>{{ pendingStop.title }}</strong> ends, and anything it was doing stops.
    </ConfirmDialog>
  </section>
</template>

<style scoped>
/* The rows are those of `SessionList`, above. */
.tasks {
  --control-size: 28px;
  --hit-target: 28px;

  display: flex;
  flex: none;
  flex-direction: column;
  max-height: 50%;
  padding: var(--space-2);
}

.title {
  flex: none;
  margin: 0;
  padding: var(--space-2);
  font-size: var(--text-small);
  font-weight: 600;
}

.list {
  display: grid;
  gap: 1px;
  min-height: 0;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.item {
  display: flex;
  align-items: center;
  min-width: 0;
  height: var(--control-size);
  border-radius: var(--radius-small);
  color: var(--text-secondary);
  font-size: var(--text-small);
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.item:hover {
  background: var(--bg-hover);
}

.item.active {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.open,
.address {
  height: 100%;
  padding: 0 var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  font: inherit;
}

.open {
  display: flex;
  flex: 1;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  color: inherit;
  text-align: left;
}

.logo {
  flex: none;
}

.name {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.state,
.address {
  flex: none;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.state {
  color: var(--text-tertiary);
}

.state.failed {
  color: var(--text-danger);
}

.address {
  padding-left: 0;
  color: var(--accent-text);
}

.address:hover {
  text-decoration: underline;
  text-underline-offset: 3px;
}

/* Takes no room until it is needed, so titles can use the full width. */
.actions {
  position: absolute;
  opacity: 0;
  pointer-events: none;
}

.item:hover .actions,
.item:focus-within .actions {
  position: static;
  opacity: 1;
  pointer-events: auto;
}

.problem {
  margin: 0;
  padding: var(--space-1) var(--space-2);
  color: var(--text-danger);
  font-size: var(--text-small);
  overflow-wrap: anywhere;
}
</style>
