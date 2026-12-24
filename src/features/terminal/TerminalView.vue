<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { isMac } from "../../lib/platform";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import WelcomeBanner from "../../ui/WelcomeBanner.vue";
import { useChatsStore } from "../chat/chats-store";
import type { GridSize } from "./api";
import { taskKey } from "./task";
import TaskOutput from "./TaskOutput.vue";
import TerminalFind from "./TerminalFind.vue";
import TerminalPane from "./TerminalPane.vue";
import { useTerminalsStore } from "./terminals-store";

const terminals = useTerminalsStore();
const { tabs, activeId, error, gridSize, pendingClose, requested, shownTask } = storeToRefs(terminals);
const { load, open, openRequested, activate, close, requestClose, hideTask } = terminals;
const chats = useChatsStore();

const pane = useTemplateRef<InstanceType<typeof TerminalPane>>("pane");
const find = useTemplateRef<InstanceType<typeof TerminalFind>>("find");

const problem = shallowRef<string | null>(null);
const ready = shallowRef(false);
const finding = shallowRef(false);
let started = false;
const pendingPaste = shallowRef<string | null>(null);

const message = computed(() => problem.value ?? error.value);
const activeTab = computed(() => tabs.value.find(({ id }) => id === activeId.value));
const pastedLines = computed(() => pendingPaste.value?.trimEnd().split(/\r\n|\r|\n/).length ?? 0);

/** The background task of the open chat that the sidebar chose. */
const task = computed(() => {
  const key = shownTask.value;
  if (!key) return null;
  return chats.active?.tasks.find((task) => taskKey(task) === key) ?? null;
});
const taskAgent = computed(() => {
  const chat = chats.active;
  if (!chat || !task.value) return "";
  return chats.subagentsOf(chat).find((subagent) => subagent.id === task.value?.subagent)?.provider ?? chat.setup.agent;
});

async function openTerminal() {
  problem.value = null;
  await open();
  pane.value?.focus();
}

// The first terminal opens by itself, once the grid size is known.
async function start(measured: GridSize) {
  gridSize.value = measured;
  if (started) return;
  started = true;
  try {
    await load();
    if (requested.value !== null) await openRequested();
    else if (tabs.value.length === 0) await open();
  } catch (reason) {
    problem.value = String(reason);
  }
  ready.value = true;
}

function confirmPaste() {
  const text = pendingPaste.value;
  pendingPaste.value = null;
  if (text !== null) void pane.value?.paste(text, true);
}

function showFind() {
  if (activeId.value === null || task.value) return;
  if (finding.value) find.value?.focus();
  finding.value = true;
}

function hideFind() {
  finding.value = false;
  pane.value?.focus();
}

function selectAt(index: number) {
  const tab = tabs.value[index];
  if (tab) activate(tab.id);
}

function handleShortcut(event: KeyboardEvent) {
  // Elsewhere Ctrl belongs to the programs in the terminal, so Shift is added.
  const modifier = isMac ? event.metaKey && !event.altKey : event.ctrlKey && event.shiftKey;
  const digit = /^Digit([1-9])$/.exec(event.code)?.[1];
  // The views take Cmd/Ctrl+1 to 5, so the terminal's own tabs add Alt on a Mac.
  const tabModifier = isMac ? event.metaKey && event.altKey : modifier;
  if (digit && tabModifier) {
    event.preventDefault();
    selectAt(Number(digit) - 1);
    return;
  }
  if (!modifier) return;
  if (event.code === "KeyT") void openTerminal();
  else if (event.code === "KeyW") {
    if (shownTask.value) hideTask();
    else if (activeId.value !== null) void requestClose(activeId.value);
  } else if (event.code === "KeyF") showFind();
  else return;
  event.preventDefault();
}

onMounted(() => pane.value?.focus());
// Ready to type after a choice in the sidebar, and after any answer to a question.
watch(
  [activeId, pendingClose, pendingPaste, shownTask],
  () => {
    if (!shownTask.value) pane.value?.focus();
  },
  { flush: "post" },
);
</script>

<template>
  <section class="terminal" aria-label="Terminal" @keydown="handleShortcut">
    <p v-if="!task && message" class="notice" role="alert">{{ message }}</p>
    <p v-else-if="!task && activeTab?.failed" class="notice" role="alert">
      The shell stopped right after it started. Check your shell profile, then open a new terminal.
    </p>

    <div class="body">
      <TerminalPane
        v-show="!task"
        ref="pane"
        :class="{ unused: activeId === null }"
        :terminal-id="activeId"
        @measured="start"
        @confirm-paste="pendingPaste = $event"
        @error="problem = $event"
      />
      <TaskOutput v-if="task" :key="taskKey(task)" :task="task" :agent="taskAgent" />
      <div v-if="ready && activeId === null && !task" class="empty">
        <WelcomeBanner />
        <p>No terminal is open.</p>
        <Button variant="primary" @click="openTerminal">New terminal</Button>
      </div>
      <TerminalFind
        v-if="finding && activeId !== null && !task"
        ref="find"
        class="find"
        :terminal-id="activeId"
        @close="hideFind"
        @error="problem = $event"
      />
    </div>

    <ConfirmDialog
      v-if="pendingPaste !== null"
      :title="pastedLines > 1 ? `Paste ${pastedLines} lines?` : 'Paste and run this command?'"
      confirm-label="Paste"
      @confirm="confirmPaste"
      @cancel="pendingPaste = null"
    >
      The shell runs each line as soon as it is pasted.
      <pre class="preview">{{ pendingPaste }}</pre>
    </ConfirmDialog>
    <ConfirmDialog
      v-if="pendingClose !== null"
      title="Close this terminal?"
      confirm-label="Close terminal"
      is-danger
      @confirm="close(pendingClose)"
      @cancel="pendingClose = null"
    >
      A program is still running in it. Closing the terminal stops the program.
    </ConfirmDialog>
  </section>
</template>

<style scoped>
/* Ends above the bottom bar, because the last line is where people type. */
.terminal {
  display: flex;
  flex-direction: column;
  height: 100%;
  padding-block: var(--space-1) var(--bottom-bar-clearance);
}

.notice {
  margin: 0;
  padding: 0 var(--space-4) var(--space-2);
  color: var(--text-danger);
  font-size: var(--text-small);
}

.body {
  position: relative;
  flex: 1;
  min-height: 0;
  padding-inline: var(--space-4);
}

.unused {
  visibility: hidden;
}

.empty {
  position: absolute;
  inset: 0;
  display: grid;
  place-content: center;
  justify-items: center;
  gap: var(--space-3);
  color: var(--text-secondary);
}

.empty p {
  margin: 0;
}

.find {
  position: absolute;
  top: 0;
  right: var(--space-4);
}

.preview {
  max-height: 160px;
  margin: var(--space-3) 0 0;
  padding: var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-root);
  color: var(--text-primary);
  font: 12px/1.5 var(--font-mono);
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
