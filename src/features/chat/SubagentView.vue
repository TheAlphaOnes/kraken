<script setup lang="ts">
import { computed, onMounted, shallowRef, useTemplateRef } from "vue";
import { ArrowLeft, ArrowUp, Play, StopCircle } from "reicon-vue";
import { useSettingsStore } from "../../lib/settings";
import { hasMainModifier } from "../../lib/platform";
import { leavesFocus } from "../../ui/beside";
import IconButton from "../../ui/IconButton.vue";
import MarkdownText from "../../ui/markdown/MarkdownText.vue";
import AgentLogo from "./AgentLogo.vue";
import { useAgentsStore } from "./agents/agents-store";
import BrailleLoader from "./BrailleLoader.vue";
import { useChatsStore, type Chat } from "./chats-store";
import { toBlocks, type Subagent, type UserMessage } from "./conversation";
import SubagentsBlock from "./SubagentsBlock.vue";
import { useStickToBottom } from "./use-stick-to-bottom";
import UserMessageView from "./UserMessage.vue";
import WorkBlock from "./WorkBlock.vue";

/** One subagent as a chat of its own, in place of the chat that it works for. */
const { chat, turns } = defineProps<{
  chat: Chat;
  /** Its work, the first one first. At least one. */
  turns: Subagent[];
}>();
const emit = defineEmits<{ close: [] }>();

const GO_ON = "Go on where you stopped.";

const agents = useAgentsStore();
const chats = useChatsStore();
const settings = useSettingsStore();

const first = computed(() => turns[0]);
const last = computed(() => turns[turns.length - 1]);
const provider = computed(() => last.value.provider ?? chat.setup.agent);
const setup = computed(() => agents.setupText(provider.value, last.value.model, last.value.effort));
const isRunning = computed(() => last.value.status === "running");
/** Without a session there is nothing to go on with. */
const canGoOn = computed(() => isRunning.value || !last.value.provider || last.value.session !== undefined);

const scroller = useTemplateRef<HTMLElement>("scroller");
const content = useTemplateRef<HTMLElement>("content");
const { onScroll } = useStickToBottom(scroller, content);

const shown = computed(() =>
  turns.map((turn) => ({
    turn,
    // The task is shown as the message that started it.
    task: asMessage(turn.id, turn.task),
    blocks: toBlocks(turn.parts ?? []),
    isRunning: turn.status === "running",
  })),
);

function asMessage(id: string, text: string): UserMessage {
  return { id, role: "user", content: [text], attachments: [] };
}

const field = useTemplateRef<HTMLTextAreaElement>("field");
const isSending = shallowRef(false);
const problem = shallowRef<string | null>(null);
const text = computed({
  get: () => chats.wordsToSubagents.get(first.value.id) ?? "",
  set: (words) => chats.wordsToSubagents.set(first.value.id, words),
});
const placeholder = computed(() =>
  last.value.provider
    ? isRunning.value
      ? "Write to this subagent while it works"
      : "Let it go on with a message"
    : `${agents.agentOf(chat.setup).name} passes it on`,
);

/** What is in the box goes only when it is what was sent. */
async function send(words: string) {
  if (!words.trim() || isSending.value || !canGoOn.value) return;
  const isOwn = words === text.value;
  isSending.value = true;
  problem.value = null;
  try {
    const isDirect = await chats.writeToSubagent(chat.id, last.value.id, words.trim());
    if (isOwn && text.value === words) chats.wordsToSubagents.delete(first.value.id);
    // The message stands in the chat, and so does the answer.
    if (!isDirect) emit("close");
  } catch (reason) {
    problem.value = `The message was not sent. ${reason instanceof Error ? reason.message : reason}`;
  } finally {
    isSending.value = false;
  }
}

function handleEnter(event: KeyboardEvent) {
  // Not the Enter that ends a word of an input method.
  if (event.isComposing || event.shiftKey) return;
  if (settings.chatSendKey === "modEnter" && !hasMainModifier(event)) return;
  event.preventDefault();
  void send(text.value);
}

onMounted(() => {
  if (field.value && !leavesFocus(field.value)) field.value.focus({ preventScroll: true });
});
</script>

<template>
  <section class="subagent" :aria-label="`Subagent: ${first.task}`" @keydown.esc.prevent="emit('close')">
    <header class="header" data-tauri-drag-region>
      <IconButton small :icon="ArrowLeft" :label="`Back to ${chat.title}`" @click="emit('close')" />
      <span class="chat">{{ chat.title }}</span>
      <span class="separator" aria-hidden="true">/</span>
      <AgentLogo :agent="provider" :size="14" />
      <h1 class="title" :title="first.task">{{ first.task }}</h1>
      <span class="facts">
        <span v-if="setup">{{ setup }}</span>
        <span v-if="isRunning" role="img" aria-label="Working"><BrailleLoader rhythm="swim" /></span>
        <span v-else-if="last.status === 'failed'" class="failed">Failed</span>
        <span v-else>Done</span>
      </span>
      <IconButton
        v-if="isRunning"
        small
        :icon="StopCircle"
        label="Stop this subagent"
        @click="chats.stopSubagent(chat.id, last.id)"
      />
      <IconButton
        v-else-if="last.status === 'failed' && canGoOn"
        small
        :icon="Play"
        label="Resume this subagent"
        :disabled="isSending"
        @click="send(GO_ON)"
      />
    </header>
    <div ref="scroller" class="scroller" data-glide="center" @scroll.passive="onScroll">
      <div ref="content" class="messages" role="log" :aria-busy="isRunning">
        <template v-for="{ turn, task, blocks, isRunning: isWorking } in shown" :key="turn.id">
          <div>
            <p v-if="!turn.isAssigned" class="from">From {{ agents.agentOf(chat.setup).name }}</p>
            <UserMessageView :message="task" />
          </div>
          <article class="agent" :aria-label="turn.agent" :aria-busy="isWorking">
            <template v-for="(block, i) in blocks" :key="i">
              <MarkdownText
                v-if="block.type === 'text'"
                :source="block.text"
                :is-writing="isWorking && i === blocks.length - 1"
              />
              <SubagentsBlock v-else-if="block.type === 'subagents'" :agents="block.agents" :provider="provider" />
              <div v-else-if="block.type === 'message'" class="written">
                <p v-if="block.by === 'agent'" class="from">From {{ agents.agentOf(chat.setup).name }}</p>
                <UserMessageView :message="asMessage(`${turn.id}-${i}`, block.text)" />
              </div>
              <WorkBlock
                v-else-if="block.type === 'work'"
                :steps="block.steps"
                :is-running="isWorking && i === blocks.length - 1"
              />
            </template>
            <p v-if="blocks.length === 0" class="empty">
              {{ isWorking ? "It has just started." : "It did nothing here, or its work was not kept." }}
            </p>
          </article>
        </template>
      </div>
    </div>
    <p v-if="problem ?? chats.error" class="problem" role="alert">{{ problem ?? chats.error }}</p>
    <form v-if="canGoOn" class="box" data-glide="center" @submit.prevent="send(text)">
      <div class="grow" :data-text="text">
        <textarea
          ref="field"
          v-model="text"
          class="field"
          rows="1"
          :placeholder="placeholder"
          :aria-label="placeholder"
          @keydown.enter="handleEnter"
        />
      </div>
      <IconButton
        small
        type="submit"
        :icon="ArrowUp"
        label="Send to this subagent"
        :disabled="!text.trim() || isSending"
      />
    </form>
    <p v-else class="problem">It was stopped before it began, so there is nothing to go on with.</p>
  </section>
</template>

<style scoped>
.subagent {
  display: flex;
  flex-direction: column;
  box-sizing: border-box;
  height: 100%;
  /* The bottom bar lies over the page. */
  padding-bottom: calc(var(--bottom-bar-clearance) - var(--space-1));
}

.header {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  height: var(--header-height);
  padding-inline: var(--space-2) var(--space-4);
  font-size: var(--text-small);
  white-space: nowrap;
}

/* The name of the subagent is what the user looks for, so the chat gets shorter first. */
.chat {
  flex: 0 100 auto;
  min-width: 48px;
  overflow: hidden;
  color: var(--text-secondary);
  text-overflow: ellipsis;
}

.separator {
  color: var(--text-tertiary);
}

.title {
  min-width: 0;
  margin: 0;
  overflow: hidden;
  font-size: inherit;
  font-weight: 500;
  text-overflow: ellipsis;
}

.facts {
  display: flex;
  flex: none;
  gap: var(--space-3);
  margin-left: auto;
  color: var(--text-tertiary);
}

.failed {
  color: var(--text-danger);
}

.problem {
  margin: 0;
  padding: 0 var(--space-4) var(--space-3);
  color: var(--text-danger);
  font-size: var(--text-small);
}

.scroller {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
}

.messages {
  user-select: text;
  -webkit-user-select: text;
  display: grid;
  gap: calc(var(--space-6) + var(--space-2));
  max-width: var(--composer-width);
  margin-inline: auto;
  padding: var(--space-6) var(--space-4);
}

.messages > * {
  min-width: 0;
}

.agent {
  display: grid;
  gap: var(--space-4);
  min-width: 0;
}

.agent > * {
  min-width: 0;
}

/* The buttons of the message lie in the space below it. */
.agent > .written {
  margin-block: var(--space-2) var(--space-4);
}

.from {
  margin: 0 0 var(--space-1);
  color: var(--text-tertiary);
  font-size: var(--text-small);
  text-align: right;
}

.box {
  display: flex;
  flex: none;
  align-items: end;
  gap: var(--space-1);
  box-sizing: border-box;
  width: calc(100% - 2 * var(--space-3));
  max-width: var(--composer-width);
  margin: 0 auto;
  padding: var(--space-2);
  border-radius: 16px;
  background: var(--bg-root);
  box-shadow: var(--shadow-panel);
}

/* In the middle of one line, and beside the last of several. */
.box > :last-child {
  margin-bottom: 4px;
}

[data-beside] .box {
  background: var(--bg-panel);
}

/* The hidden copy of the text gives the field its height. */
.grow {
  display: grid;
  flex: 1;
  min-width: 0;
  max-height: 200px;
  overflow-y: auto;
}

.grow::after {
  content: attr(data-text) " ";
  visibility: hidden;
}

.grow::after,
.field {
  grid-area: 1 / 1;
  box-sizing: border-box;
  min-width: 0;
  margin: 0;
  padding: 5px var(--space-2);
  border: 0;
  font: inherit;
  line-height: 22px;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.field {
  overflow: hidden;
  outline: none;
  background: none;
  color: var(--text-primary);
  resize: none;
}

.field::placeholder {
  color: var(--text-tertiary);
}

.empty {
  margin: 0;
  color: var(--text-secondary);
  font-size: var(--text-small);
}
</style>
