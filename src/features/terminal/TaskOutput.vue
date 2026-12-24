<script setup lang="ts">
import { onScopeDispose, shallowRef, watch } from "vue";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import AgentLogo from "../chat/AgentLogo.vue";
import type { BackgroundTask } from "../chat/agents/agent";
import { OUTCOMES } from "./task";

const { task, agent } = defineProps<{
  task: BackgroundTask;
  agent: string;
}>();

/** How often the shown output is read again. */
const READ_TIME = 2000;

const output = shallowRef<string | null>(null);
const problem = shallowRef("");
const pendingStop = shallowRef(false);
let timer: number | undefined;

function clearTimer() {
  window.clearTimeout(timer);
  timer = undefined;
}

async function read() {
  clearTimer();
  if (!task.hasOutput) {
    output.value = "";
    return;
  }
  try {
    output.value = await task.output();
    problem.value = "";
  } catch (reason) {
    problem.value = String(reason);
  }
  if (task.endedAt === undefined) timer = window.setTimeout(() => void read(), READ_TIME);
}

watch(
  () => task,
  () => {
    output.value = null;
    problem.value = "";
    void read();
  },
  { immediate: true },
);

onScopeDispose(clearTimer);

async function confirmStop() {
  pendingStop.value = false;
  try {
    await task.stop();
  } catch (reason) {
    problem.value = String(reason);
  }
}
</script>

<template>
  <section class="task" aria-label="Background task">
    <header class="head">
      <AgentLogo :agent="agent" :size="16" />
      <h2 class="title">{{ task.title }}</h2>
      <span class="state" :class="task.status">{{ OUTCOMES[task.status] }}</span>
      <Button v-if="task.status === 'running'" class="stop" @click="pendingStop = true">Stop task</Button>
    </header>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <pre class="output" tabindex="0">{{
      output || (task.hasOutput ? "Reading…" : "This task printed nothing.")
    }}</pre>
    <ConfirmDialog
      v-if="pendingStop"
      title="Stop this background task?"
      confirm-label="Stop task"
      is-danger
      @confirm="confirmStop"
      @cancel="pendingStop = false"
    >
      <strong>{{ task.title }}</strong> ends, and anything it was doing stops.
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.task {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.head {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-1) 0 var(--space-2);
}

.title {
  flex: 1;
  min-width: 0;
  margin: 0;
  overflow: hidden;
  font-size: var(--text-small);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.state {
  flex: none;
  color: var(--text-tertiary);
  font-size: var(--text-small);
}

.state.failed {
  color: var(--text-danger);
}

.stop {
  flex: none;
}

.problem {
  margin: 0 0 var(--space-2);
  color: var(--text-danger);
  font-size: var(--text-small);
}

.output {
  flex: 1;
  min-height: 0;
  margin: 0;
  padding: var(--space-2);
  border-radius: var(--radius-medium);
  background: var(--bg-root);
  color: var(--text-secondary);
  font: 12px/1.5 var(--font-mono);
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
