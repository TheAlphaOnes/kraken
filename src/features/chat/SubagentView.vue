<script setup lang="ts">
import { computed, useTemplateRef } from "vue";
import { ArrowLeft, X } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import AgentLogo from "./AgentLogo.vue";
import { useAgentsStore } from "./agents/agents-store";
import BrailleLoader from "./BrailleLoader.vue";
import { toBlocks, type Subagent, type UserMessage } from "./conversation";
import MarkdownText from "../../ui/markdown/MarkdownText.vue";
import SubagentsBlock from "./SubagentsBlock.vue";
import { useStickToBottom } from "./use-stick-to-bottom";
import UserMessageView from "./UserMessage.vue";
import WorkBlock from "./WorkBlock.vue";

/** What one subagent did, in place of its chat. */
const { subagent, chatTitle, provider } = defineProps<{
  subagent: Subagent;
  chatTitle: string;
  provider: string;
  /** Why it could not be stopped. */
  problem: string | null;
}>();
const emit = defineEmits<{ close: []; stop: [] }>();

const agents = useAgentsStore();
const setup = computed(() => agents.setupText(subagent.provider ?? provider, subagent.model, subagent.effort));

const scroller = useTemplateRef<HTMLElement>("scroller");
const content = useTemplateRef<HTMLElement>("content");
const { onScroll } = useStickToBottom(scroller, content);

const blocks = computed(() => toBlocks(subagent.parts ?? []));
const isRunning = computed(() => subagent.status === "running");

/** The task is shown as the message that started it. */
const task = computed<UserMessage>(() => ({
  id: subagent.id,
  role: "user",
  content: [subagent.task],
  attachments: [],
}));
</script>

<template>
  <section class="subagent" :aria-label="`Subagent: ${subagent.task}`" @keydown.esc.prevent="emit('close')">
    <header class="header" data-tauri-drag-region>
      <IconButton small :icon="ArrowLeft" :label="`Back to ${chatTitle}`" @click="emit('close')" />
      <span class="chat">{{ chatTitle }}</span>
      <span class="separator" aria-hidden="true">/</span>
      <AgentLogo :agent="subagent.provider ?? provider" :size="14" />
      <h1 class="title" :title="subagent.task">{{ subagent.task }}</h1>
      <span class="facts">
        <span v-if="setup" class="setup">{{ setup }}</span>
        <span v-if="isRunning" class="running" role="img" aria-label="Working"><BrailleLoader rhythm="swim" /></span>
        <span v-else-if="subagent.status === 'failed'" class="failed">Failed</span>
        <span v-else>Done</span>
      </span>
      <IconButton v-if="isRunning" small :icon="X" label="Stop this subagent" @click="emit('stop')" />
    </header>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <div ref="scroller" class="scroller" @scroll.passive="onScroll">
      <div ref="content" class="messages" role="log" :aria-busy="isRunning">
        <UserMessageView :message="task" />
        <article class="agent" :aria-label="subagent.agent" :aria-busy="isRunning">
          <template v-for="(block, i) in blocks" :key="i">
            <MarkdownText
              v-if="block.type === 'text'"
              :source="block.text"
              :is-writing="isRunning && i === blocks.length - 1"
            />
            <SubagentsBlock v-else-if="block.type === 'subagents'" :agents="block.agents" :provider="provider" />
            <WorkBlock v-else :steps="block.steps" :is-running="isRunning && i === blocks.length - 1" />
          </template>
          <p v-if="blocks.length === 0" class="empty">
            {{
              isRunning
                ? "It has just started."
                : "Its work was not kept. KrakenCode keeps the work of subagents that run from now on."
            }}
          </p>
        </article>
      </div>
    </div>
  </section>
</template>

<style scoped>
.subagent {
  display: flex;
  flex-direction: column;
  height: 100%;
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

.setup,
.running {
  color: var(--text-secondary);
}

.failed {
  color: var(--text-danger);
}

.problem {
  margin: 0;
  padding-inline: var(--space-4);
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

.empty {
  margin: 0;
  color: var(--text-secondary);
  font-size: var(--text-small);
}
</style>
