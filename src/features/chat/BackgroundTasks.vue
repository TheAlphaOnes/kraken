<script setup lang="ts">
import { openUrl } from "@tauri-apps/plugin-opener";
import { computed, nextTick, onScopeDispose, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Activity, ChevronDown, TerminalSquare, X } from "reicon-vue";
import { shortAge } from "../../lib/age";
import { useClock } from "../../lib/clock";
import IconButton from "../../ui/IconButton.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import { usePopup } from "../../ui/use-popup";
import { keyOf } from "../terminal/task-terminals-store";
import AgentLogo from "./AgentLogo.vue";
import type { BackgroundTask } from "./agents/agent";
import { useChatsStore, type Chat } from "./chats-store";

/** What the agents of this chat left running, such as a server. */
const { chat } = defineProps<{ chat: Chat }>();
const emit = defineEmits<{ close: []; open: [key: string] }>();

/** How often the shown output is read again. */
const READ_TIME = 2000;
const OUTCOMES = { running: "", stopping: "Stopping…", ended: "Ended", failed: "Failed", stopped: "Stopped" };

const chats = useChatsStore();
const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const list = useTemplateRef<HTMLElement>("list");
const pendingStop = shallowRef<BackgroundTask | null>(null);
const { isOpen, open, leave, handleFocusOut } = usePopup(
  root,
  () => emit("close"),
  () => pendingStop.value !== null,
);

const running = computed(() => chats.runningTasks(chat));
const summary = computed(() => {
  if (running.value.length > 0) return `${running.value.length} running`;
  const last = chat.tasks[chat.tasks.length - 1];
  return last ? OUTCOMES[last.status] : "";
});
const now = useClock(() => isOpen.value && running.value.length > 0);
const problem = shallowRef("");

const subagentOf = (task: BackgroundTask) => chats.subagentsOf(chat).find((subagent) => subagent.id === task.subagent);

function about(task: BackgroundTask): string {
  const subagent = subagentOf(task);
  const hint = task.hasOutput ? "\nPress to show what it printed" : "";
  return (subagent ? `${task.title}\nSubagent: ${subagent.task}` : task.title) + hint;
}

function timeOf({ startedAt, endedAt }: BackgroundTask): string {
  const end = endedAt ?? now.value;
  const seconds = Math.max(0, Math.floor((end - startedAt) / 1000));
  return seconds < 60 ? `${seconds}s` : shortAge(startedAt, end);
}

async function act(work: Promise<unknown>) {
  problem.value = "";
  await work.catch((reason) => (problem.value = String(reason)));
}

const openPage = ({ port }: BackgroundTask) => void act(openUrl(`http://localhost:${port}`));
/** Asks first, because a process that ends cannot be brought back. */
function stop(task: BackgroundTask, event: MouseEvent) {
  (event.currentTarget as HTMLElement).closest(".task")?.querySelector<HTMLElement>(".name")?.focus();
  pendingStop.value = task;
}

function confirmStop() {
  const task = pendingStop.value;
  pendingStop.value = null;
  if (task) void act(task.stop());
}

function cancelStop() {
  pendingStop.value = null;
}

// The output

const shown = shallowRef<string | null>(null);
const output = shallowRef<string | null>(null);
let timer: number | undefined;

async function read(key: string) {
  window.clearTimeout(timer);
  const task = chat.tasks.find((task) => keyOf(task) === key);
  if (!task) return;
  await act(
    task.output().then((text) => {
      if (shown.value === key) output.value = text;
    }),
  );
  if (shown.value === key && task.endedAt === undefined) timer = window.setTimeout(() => void read(key), READ_TIME);
}

function toggle(task: BackgroundTask) {
  const key = keyOf(task);
  output.value = null;
  shown.value = shown.value === key || !task.hasOutput ? null : key;
  if (shown.value) void read(key);
}

watch(isOpen, (open) => {
  if (!open) shown.value = null;
});
onScopeDispose(() => {
  shown.value = null;
  window.clearTimeout(timer);
});

// The keyboard

async function show() {
  problem.value = "";
  open();
  await nextTick();
  list.value?.querySelector<HTMLElement>(".name")?.focus();
}

/** Up and down go to another task, left and right to what can be done with it. */
function handleKey(event: KeyboardEvent) {
  const step = { ArrowDown: 1, ArrowUp: -1, ArrowRight: 1, ArrowLeft: -1 }[event.key];
  const row = (event.target as HTMLElement).closest(".task");
  if (!step || !row) return;
  const isRow = event.key === "ArrowDown" || event.key === "ArrowUp";
  const places = [...((isRow ? list.value : row)?.querySelectorAll<HTMLElement>(isRow ? ".name" : "button") ?? [])];
  const from = isRow ? row.querySelector<HTMLElement>(".name") : (event.target as HTMLElement);
  const next = places.indexOf(from as HTMLElement) + step;
  places[isRow ? (next + places.length) % places.length : next]?.focus();
  event.preventDefault();
}

// The focus must not get lost with a task that goes away.
watch(
  () => chat.tasks.map(keyOf).join(),
  async () => {
    const hadFocus = list.value?.contains(document.activeElement);
    await nextTick();
    if (hadFocus && !root.value?.contains(document.activeElement)) {
      list.value?.querySelector<HTMLElement>(".name")?.focus();
    }
  },
);
</script>

<template>
  <div ref="root" class="picker tasks" @focusout="handleFocusOut" @keydown.esc.prevent="leave">
    <button
      type="button"
      class="quiet"
      :aria-expanded="isOpen"
      :aria-controls="id"
      title="Background tasks of this chat"
      @click="isOpen ? leave() : show()"
    >
      <Activity :class="{ running: running.length > 0 }" :size="14" aria-hidden="true" />
      {{ summary }}
    </button>
    <Transition name="menu">
      <div v-if="isOpen" :id="id" class="menu" role="group" aria-label="Background tasks" @keydown="handleKey">
        <ul ref="list" class="list">
          <li v-for="task in chat.tasks" :key="keyOf(task)" class="task" :class="{ over: task.endedAt }">
            <div class="row">
              <AgentLogo class="logo" :agent="subagentOf(task)?.provider ?? chat.setup.agent" :size="14" />
              <button
                type="button"
                class="name"
                :title="about(task)"
                :aria-expanded="task.hasOutput ? shown === keyOf(task) : undefined"
                @click="toggle(task)"
              >
                <span class="text">{{ task.title }}</span>
                <ChevronDown v-if="task.hasOutput" class="chevron" :size="12" aria-hidden="true" />
              </button>
              <button
                v-if="task.port && !task.endedAt"
                type="button"
                class="address"
                :title="`Open localhost:${task.port} in the browser`"
                @click="openPage(task)"
              >
                localhost:{{ task.port }}
              </button>
              <span class="state" :class="task.status">{{ OUTCOMES[task.status] || timeOf(task) }}</span>
              <IconButton
                small
                :icon="TerminalSquare"
                :label="`Open ${task.title} in the terminal`"
                @click="emit('open', keyOf(task))"
              />
              <IconButton
                v-if="task.status === 'running'"
                small
                class="stop"
                :icon="X"
                :label="`Stop ${task.title}`"
                @click="stop(task, $event)"
              />
            </div>
            <pre v-if="shown === keyOf(task) && output !== null" class="output" tabindex="0">{{
              output || "Nothing printed yet."
            }}</pre>
          </li>
        </ul>
        <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>
      </div>
    </Transition>
    <ConfirmDialog
      v-if="pendingStop"
      title="Stop this background task?"
      confirm-label="Stop task"
      is-danger
      @confirm="confirmStop"
      @cancel="cancelStop"
    >
      <strong>{{ pendingStop.title }}</strong> ends, and anything it was doing stops.
    </ConfirmDialog>
  </div>
</template>

<style scoped src="../../ui/picker-menu.css"></style>
<style scoped>
.tasks {
  flex: none;
  margin-left: auto;
}

.quiet {
  font-variant-numeric: tabular-nums;
}

/* The limit is at the end of the line, next to this. */
.tasks + :deep(.limit) {
  margin-left: 0;
}

.menu {
  right: 0;
  width: 420px;
  transform-origin: bottom right;
}

.list {
  max-height: 360px;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.row {
  --control-size: 24px;
  --hit-target: 24px;

  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: 32px;
  padding-inline: var(--space-2) var(--space-1);
  border-radius: var(--radius-medium);
}

.row:is(:hover, :focus-within) {
  background: var(--bg-hover);
}

.logo {
  flex: none;
}

.name,
.address {
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: inherit;
  font: inherit;
  text-align: left;
}

.name {
  display: flex;
  flex: 1;
  align-items: center;
  gap: var(--space-1);
}

/* Its row lights up. */
.name:focus-visible {
  outline: none;
}

.text {
  overflow: hidden;
  text-overflow: ellipsis;
}

.chevron {
  flex: none;
  color: var(--text-tertiary);
  transition: transform var(--duration-fast) var(--ease-out);
}

.name[aria-expanded="true"] .chevron {
  transform: rotate(180deg);
}

.over .name {
  color: var(--text-secondary);
}

.address {
  flex: none;
  color: var(--accent-text);
}

.address:hover {
  text-decoration: underline;
  text-underline-offset: 3px;
}

.state {
  flex: none;
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
}

.running {
  color: var(--text-running);
}

.state.failed {
  color: var(--text-danger);
}

.output {
  max-height: 180px;
  margin: 0;
  padding: var(--space-1) var(--space-2) var(--space-2) calc(14px + 2 * var(--space-2));
  overflow: auto;
  color: var(--text-secondary);
  font-family: var(--font-mono);
  font-size: 12px;
  line-height: 1.5;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.problem {
  color: var(--text-danger);
}
</style>
