<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, useTemplateRef } from "vue";
import { Add } from "reicon-vue";
import { useFileDrop } from "../../lib/file-drop";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import { useProjectStore } from "../project/project-store";
import AgentMessage from "./AgentMessage.vue";
import { useChatsStore, type Chat, type Draft } from "./chats-store";
import type { ChatAction } from "./composer/commands";
import Composer from "./composer/Composer.vue";
import type { Mention } from "./conversation";
import { useStickToBottom } from "./use-stick-to-bottom";
import SubagentView from "./SubagentView.vue";
import UserMessage from "./UserMessage.vue";

/** Give it a key per chat. */
const { chat, actions, findMentions, readMention } = defineProps<{
  chat: Chat;
  /** Commands of the app, offered after a slash. */
  actions: ChatAction[];
  findMentions: () => Promise<Mention[]>;
  /** Adds what the agent cannot look up itself. */
  readMention: (mention: Mention) => Promise<Mention>;
}>();

const { project } = storeToRefs(useProjectStore());
const chats = useChatsStore();

const view = useTemplateRef<HTMLElement>("view");
const scroller = useTemplateRef<HTMLElement>("scroller");
const content = useTemplateRef<HTMLElement>("content");
const composer = useTemplateRef<InstanceType<typeof Composer>>("composer");

const { isFollowing, onScroll, follow } = useStickToBottom(scroller, content);
const { isOver } = useFileDrop(view, (paths) => composer.value?.attachPaths(paths));

async function send(draft: Draft) {
  const pieces = draft.content.map((piece) => (typeof piece === "string" ? piece : readMention(piece)));
  chats.send(chat.id, { ...draft, content: await Promise.all(pieces) });
  follow();
}

/** The subagent whose work is shown instead of the chat. */
const subagent = computed(() => chats.subagentsOf(chat).find(({ id }) => id === chats.shownSubagent) ?? null);

function startNew() {
  chats.create(chat.project);
  composer.value?.focus();
}
</script>

<template>
  <SubagentView
    v-if="subagent"
    :subagent="subagent"
    :chat-title="chat.title"
    :provider="chat.setup.agent"
    @close="chats.shownSubagent = null"
  />
  <section v-else ref="view" class="chat" aria-label="Chat">
    <header v-if="chat.messages.length > 0" class="header" data-tauri-drag-region>
      <template v-if="project">
        <span class="project">{{ project.name }}</span>
        <span class="separator" aria-hidden="true">/</span>
      </template>
      <h1 class="title" :title="chat.title">
        {{ chat.title }}
      </h1>
      <IconButton class="new" :icon="Add" label="New chat" @click="startNew" />
    </header>
    <div ref="scroller" class="scroller" @scroll.passive="onScroll">
      <div v-if="chat.isLoaded && chat.messages.length === 0" class="empty">
        <slot name="empty" />
      </div>
      <div ref="content" class="messages" role="log">
        <template v-for="(message, i) in chat.messages" :key="message.id">
          <UserMessage v-if="message.role === 'user'" :message="message" />
          <AgentMessage
            v-else
            :message="message"
            :is-last="i === chat.messages.length - 1"
            @retry="chats.retry(chat.id)"
            @stop="chats.stop(chat.id)"
            @answer="(approval, choice) => chats.answerApproval(chat.id, approval, choice)"
            @open-subagent="chats.showSubagent(chat, $event)"
          />
        </template>
      </div>
    </div>

    <div class="footer">
      <div class="above">
        <Button v-if="!isFollowing && chat.messages.length > 0" class="jump" @click="follow">Jump to latest</Button>
      </div>
      <p v-if="chats.error" class="notice problem" role="alert">
        {{ chats.error }}
      </p>
      <!-- A chat that could not be read must not be written over. -->
      <Composer
        v-if="chat.isLoaded"
        ref="composer"
        :chat-id="chat.id"
        :setup="chat.setup"
        :is-working="chat.isWorking"
        :is-drop-target="isOver"
        :actions="actions"
        :find-mentions="findMentions"
        @send="send"
        @stop="chats.stop(chat.id)"
        @clear="startNew"
        @set-up="chats.setUp(chat.id, $event)"
      />
    </div>
  </section>
</template>

<style scoped>
.chat {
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
  padding-inline: var(--space-4) var(--space-1);
  font-size: var(--text-small);
  white-space: nowrap;
}

/* The text must not block moving the window. */
.header > :not(.new) {
  pointer-events: none;
}

.project {
  color: var(--text-secondary);
}

.separator {
  color: var(--text-tertiary);
}

.title {
  margin: 0;
  overflow: hidden;
  font-size: inherit;
  font-weight: 500;
  text-overflow: ellipsis;
}

.new {
  margin-left: auto;
}

.scroller {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-anchor: none; /* Following new content is done by hand. */
}

.empty {
  display: grid;
  place-content: center;
  justify-items: center;
  gap: var(--space-6);
  height: 100%;
  padding: var(--space-6);
}

.messages {
  display: grid;
  gap: calc(var(--space-6) + var(--space-2));
  max-width: var(--composer-width);
  margin-inline: auto;
  padding-inline: var(--space-4);
}

.messages:not(:empty) {
  padding-block: var(--space-6);
}

.messages > * {
  min-width: 0;
}

/* As wide as the bottom bar, and as far above it as the bar is from the edge. */
.footer {
  position: relative;
  width: 100%;
  max-width: calc(var(--composer-width) + 2 * var(--space-3));
  margin-inline: auto;
  padding: 0 var(--space-3) calc(var(--bottom-bar-clearance) - var(--space-1));
}

.above {
  position: absolute;
  inset: auto 0 calc(100% + var(--space-2));
  display: flex;
  justify-content: center;
  pointer-events: none;
}

.jump {
  /* Opaque, so the message behind it does not show through. */
  background: var(--bg-raised);
  box-shadow: var(--shadow-panel);
  pointer-events: auto;
}

.jump.jump:hover {
  background: var(--bg-panel);
}

.notice {
  margin: 0;
  padding: 0 var(--space-3) var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.problem {
  color: var(--text-danger);
}

.quiet {
  padding: var(--space-1);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  font-size: var(--text-small);
  text-decoration: underline;
  text-decoration-color: var(--border-strong);
  text-underline-offset: 3px;
}

.quiet:hover {
  color: var(--text-primary);
}
</style>
